use anyhow::{anyhow, Context, Result};
use image::imageops::FilterType;
use ort::ep::CPU;
use ort::session::{builder::GraphOptimizationLevel, Session};
use ort::value::Tensor;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::io::{self, BufRead, Write};
use std::path::Path;

const CLIP_MEAN: [f32; 3] = [0.48145466, 0.4578275, 0.40821073];
const CLIP_STD: [f32; 3] = [0.26862954, 0.26130258, 0.27577711];

#[derive(Deserialize)]
struct RpcRequest {
    id: serde_json::Value,
    method: String,
    params: Option<serde_json::Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClassifyParams {
    #[serde(default)]
    config: serde_json::Value,
    items: Vec<MediaInput>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MediaInput {
    id: i64,
    path: String,
    thumb_path: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ItemResult {
    id: i64,
    tags: Vec<TagOut>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TagOut {
    name: String,
    category: String,
    confidence: f32,
}

#[derive(Deserialize)]
struct CategoryEmbedding {
    name: String,
    category: String,
    embedding: Vec<f32>,
}

fn main() {
    if let Err(e) = run() {
        let err_resp = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "error": { "code": -32000, "message": e.to_string() }
        });
        let _ = writeln!(io::stdout(), "{}", err_resp);
    }
}

fn run() -> Result<()> {
    let exe_dir = std::env::current_exe()?
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf();
    let plugin_root = if exe_dir.join("model").exists() {
        exe_dir
    } else if exe_dir.parent().map_or(false, |p| p.join("model").exists()) {
        exe_dir.parent().unwrap().to_path_buf()
    } else {
        std::env::current_dir()?
    };

    let model_path = plugin_root.join("model").join("vision_model_quantized.onnx");
    let emb_path = plugin_root.join("model").join("category_embeddings.json");

    let categories: Vec<CategoryEmbedding> = serde_json::from_str(
        &std::fs::read_to_string(&emb_path)
            .with_context(|| format!("Failed to read {}", emb_path.display()))?,
    )?;

    let env = ort::init()
        .with_name("photosee-clip")
        .build()
        .map_err(|e| anyhow!("ort init failed: {e}"))?;

    // Build ONNX Runtime session (INT8 quantized ViT-B/32 runs blazing fast on AVX-512/VNNI CPU)
    let mut session = Session::builder(&env)
        .map_err(|e| anyhow!("session builder failed: {e}"))?
        .with_optimization_level(GraphOptimizationLevel::Level3)
        .map_err(|e| anyhow!("opt level failed: {e}"))?
        .with_intra_threads(8)
        .map_err(|e| anyhow!("intra threads failed: {e}"))?
        .with_execution_providers([CPU::default().build()])
        .map_err(|e| anyhow!("ep failed: {e}"))?
        .commit_from_file(&model_path)
        .map_err(|e| anyhow!("Failed to load ONNX model {}: {e}", model_path.display()))?;

    let stdin = io::stdin();
    let mut stdout = io::stdout();

    for line in stdin.lock().lines() {
        let line = line?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let req: RpcRequest = serde_json::from_str(trimmed)?;
        if req.method != "classify_batch" {
            let resp = serde_json::json!({
                "jsonrpc": "2.0",
                "id": req.id,
                "result": []
            });
            writeln!(stdout, "{}", resp)?;
            stdout.flush()?;
            continue;
        }

        let params: ClassifyParams = serde_json::from_value(
            req.params.unwrap_or_else(|| serde_json::json!({"items": []})),
        )?;

        let min_conf = params
            .config
            .get("minConfidence")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.22) as f32;
        let top_k = params
            .config
            .get("topK")
            .and_then(|v| v.as_u64())
            .unwrap_or(2)
            .clamp(1, 5) as usize;

        let results = classify_items(&mut session, &categories, &params.items, min_conf, top_k)?;
        let resp = serde_json::json!({
            "jsonrpc": "2.0",
            "id": req.id,
            "result": results
        });
        writeln!(stdout, "{}", resp)?;
        stdout.flush()?;
    }

    Ok(())
}

fn classify_items(
    session: &mut Session,
    categories: &[CategoryEmbedding],
    items: &[MediaInput],
    min_conf: f32,
    top_k: usize,
) -> Result<Vec<ItemResult>> {
    let mut all_results = Vec::with_capacity(items.len());
    const BATCH_SIZE: usize = 32;

    for chunk in items.chunks(BATCH_SIZE) {
        // Parallel image decode + 224x224 CLIP normalization
        let decoded: Vec<(i64, Option<Vec<f32>>)> = chunk
            .par_iter()
            .map(|item| {
                let target = item
                    .thumb_path
                    .as_deref()
                    .filter(|p| Path::new(p).exists())
                    .unwrap_or(item.path.as_str());
                let tensor_data = preprocess_clip_image(Path::new(target)).ok();
                (item.id, tensor_data)
            })
            .collect();

        let valid: Vec<(i64, Vec<f32>)> = decoded
            .into_iter()
            .filter_map(|(id, opt)| opt.map(|v| (id, v)))
            .collect();

        if valid.is_empty() {
            continue;
        }

        let b = valid.len();
        let mut flat = Vec::with_capacity(b * 3 * 224 * 224);
        for (_, v) in &valid {
            flat.extend_from_slice(v);
        }

        let input_tensor = Tensor::from_array(([b, 3, 224, 224], flat))
            .map_err(|e| anyhow!("tensor creation failed: {e}"))?;
        let outputs = session
            .run(ort::inputs!["pixel_values" => input_tensor])
            .map_err(|e| anyhow!("inference failed: {e}"))?;

        let out_val = outputs
            .get("image_embeds")
            .ok_or_else(|| anyhow!("Missing 'image_embeds' output from CLIP vision model"))?;

        let (shape, data) = out_val
            .try_extract_tensor::<f32>()
            .map_err(|e| anyhow!("extract tensor failed: {e}"))?;
        let dim = *shape.last().ok_or_else(|| anyhow!("Invalid output shape"))? as usize;

        for (row_idx, (media_id, _)) in valid.iter().enumerate() {
            let start = row_idx * dim;
            let slice = &data[start..start + dim];
            let norm = slice.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-8);

            // Compute cosine similarity against all category embeddings
            let mut sims: Vec<(usize, f32)> = categories
                .iter()
                .enumerate()
                .map(|(ci, cat)| {
                    let dot: f32 = slice
                        .iter()
                        .zip(cat.embedding.iter())
                        .map(|(a, b)| (a / norm) * b)
                        .sum();
                    (ci, dot)
                })
                .collect();

            // CLIP official logit_scale (~100.0) for crisp zero-shot probability calibration
            let scale = 100.0f32;
            let max_logit = sims
                .iter()
                .map(|(_, s)| *s * scale)
                .fold(f32::NEG_INFINITY, f32::max);
            let sum_exp: f32 = sims.iter().map(|(_, s)| (*s * scale - max_logit).exp()).sum();

            let mut scored: Vec<(usize, f32, f32)> = sims
                .drain(..)
                .map(|(ci, raw_cos)| {
                    let prob = (raw_cos * scale - max_logit).exp() / sum_exp;
                    (ci, prob, raw_cos)
                })
                .collect();

            scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

            let mut tags = Vec::new();
            for (ci, prob, raw_cos) in scored.into_iter().take(top_k) {
                if prob >= min_conf && raw_cos >= 0.18 {
                    tags.push(TagOut {
                        name: categories[ci].name.clone(),
                        category: categories[ci].category.clone(),
                        confidence: (prob * 100.0).round() / 100.0,
                    });
                }
            }

            all_results.push(ItemResult {
                id: *media_id,
                tags,
            });
        }
    }

    Ok(all_results)
}

fn preprocess_clip_image(path: &Path) -> Result<Vec<f32>> {
    let img = image::open(path)?;
    let (w, h) = (img.width(), img.height());
    let side = w.min(h);
    let cropped = img.crop_imm((w - side) / 2, (h - side) / 2, side, side);
    let resized = cropped.resize_exact(224, 224, FilterType::Triangle).to_rgb8();

    let hw = 224 * 224;
    let mut out = vec![0f32; 3 * hw];
    for (idx, px) in resized.pixels().enumerate() {
        out[idx] = (px[0] as f32 / 255.0 - CLIP_MEAN[0]) / CLIP_STD[0];
        out[hw + idx] = (px[1] as f32 / 255.0 - CLIP_MEAN[1]) / CLIP_STD[1];
        out[2 * hw + idx] = (px[2] as f32 / 255.0 - CLIP_MEAN[2]) / CLIP_STD[2];
    }
    Ok(out)
}
