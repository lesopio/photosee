import React from "react";
import appIcon from "../assets/app-icon.png";

export const BrandLogo: React.FC<{ size?: number }> = ({ size = 30 }) => (
  <img
    src={appIcon}
    width={size}
    height={size}
    alt="PhotoSee"
    draggable={false}
    className="shrink-0 rounded-[8px] object-contain shadow-xs"
  />
);
