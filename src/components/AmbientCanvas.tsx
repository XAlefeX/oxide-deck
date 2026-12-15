import React, { useEffect, useRef } from "react";
import { WallpaperTheme } from "../types";

interface AmbientCanvasProps {
  theme: WallpaperTheme;
  animated: boolean;
  activeCount: number;
}

interface Particle {
  x: number;
  y: number;
  r: number;
  vx: number;
  vy: number;
  alpha: number;
  huePick: number;
}

const THEME_PALETTES: Record<
  WallpaperTheme,
  { waveA: string; waveB: string; dotA: string; dotB: string; filter: string }
> = {
  oxideAurora: {
    waveA: "rgba(242, 92, 42, 0.16)",
    waveB: "rgba(38, 182, 218, 0.13)",
    dotA: "rgba(255, 128, 74, 0.65)",
    dotB: "rgba(92, 214, 245, 0.55)",
    filter: "saturate(1.18) brightness(0.92)",
  },
  cyberPrism: {
    waveA: "rgba(34, 211, 238, 0.17)",
    waveB: "rgba(245, 158, 11, 0.13)",
    dotA: "rgba(56, 224, 248, 0.68)",
    dotB: "rgba(250, 182, 58, 0.56)",
    filter: "hue-rotate(155deg) saturate(1.28) brightness(0.9)",
  },
  midnightPulse: {
    waveA: "rgba(234, 88, 12, 0.19)",
    waveB: "rgba(16, 185, 129, 0.12)",
    dotA: "rgba(251, 146, 60, 0.7)",
    dotB: "rgba(52, 211, 153, 0.55)",
    filter: "saturate(1.25) contrast(1.05) brightness(0.9)",
  },
};

export const AmbientCanvas: React.FC<AmbientCanvasProps> = ({
  theme,
  animated,
  activeCount,
}) => {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const activeRef = useRef(activeCount);
  activeRef.current = activeCount;

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    let width = (canvas.width = window.innerWidth);
    let height = (canvas.height = window.innerHeight);

    const onResize = () => {
      width = canvas.width = window.innerWidth;
      height = canvas.height = window.innerHeight;
    };
    window.addEventListener("resize", onResize);

    const particles: Particle[] = Array.from({ length: 42 }, (_, i) => ({
      x: ((i * 197) % 1000) / 1000 * width,
      y: ((i * 353) % 1000) / 1000 * height,
      r: 1.2 + (i % 4) * 0.65,
      vx: ((i % 5) - 2) * 0.14,
      vy: -0.18 - (i % 4) * 0.11,
      alpha: 0.25 + (i % 5) * 0.12,
      huePick: i % 2,
    }));

    const pal = THEME_PALETTES[theme] || THEME_PALETTES.oxideAurora;
    let rafId = 0;
    let phase = 0;

    const drawFrame = () => {
      ctx.clearRect(0, 0, width, height);

      const boost = activeRef.current > 0 ? 1 + Math.min(activeRef.current, 6) * 0.22 : 1;
      phase += 0.0085 * boost;

      // Ondas volumétricas suaves de luz de estúdio
      for (let w = 0; w < 2; w++) {
        ctx.beginPath();
        const baseY = height * (w === 0 ? 0.36 : 0.68);
        const amp = (w === 0 ? 54 : 42) * (activeRef.current > 0 ? 1.18 : 1);
        const freq = w === 0 ? 0.0024 : 0.0031;
        const speedOffset = w === 0 ? phase : -phase * 0.8;

        ctx.moveTo(0, height);
        for (let x = 0; x <= width; x += 24) {
          const y =
            baseY +
            Math.sin(x * freq + speedOffset) * amp +
            Math.cos(x * freq * 0.55 - speedOffset * 0.7) * (amp * 0.45);
          ctx.lineTo(x, y);
        }
        ctx.lineTo(width, height);
        ctx.closePath();

        const grad = ctx.createLinearGradient(0, baseY - amp, 0, height);
        grad.addColorStop(0, w === 0 ? pal.waveA : pal.waveB);
        grad.addColorStop(1, "rgba(10, 12, 16, 0)");
        ctx.fillStyle = grad;
        ctx.fill();
      }

      // Partículas luminosas flutuantes
      for (const p of particles) {
        if (animated) {
          p.x += p.vx * boost;
          p.y += p.vy * boost;
          if (p.y < -10) {
            p.y = height + 10;
            p.x = Math.random() * width;
          }
          if (p.x < -10) p.x = width + 10;
          if (p.x > width + 10) p.x = -10;
        }

        const pulse = 0.65 + 0.35 * Math.sin(phase * 2.2 + p.x * 0.01);
        ctx.beginPath();
        ctx.arc(p.x, p.y, p.r, 0, Math.PI * 2);
        ctx.fillStyle = p.huePick === 0 ? pal.dotA : pal.dotB;
        ctx.globalAlpha = p.alpha * pulse;
        ctx.fill();
      }
      ctx.globalAlpha = 1;

      if (animated) {
        rafId = window.requestAnimationFrame(drawFrame);
      }
    };

    drawFrame();

    return () => {
      window.removeEventListener("resize", onResize);
      if (rafId) window.cancelAnimationFrame(rafId);
    };
  }, [theme, animated]);

  const pal = THEME_PALETTES[theme] || THEME_PALETTES.oxideAurora;

  return (
    <div className="ambient-backdrop" aria-hidden="true">
      <div
        className={`ambient-wallpaper-img ${animated ? "breathing" : ""}`}
        style={{ filter: pal.filter }}
      />
      <canvas ref={canvasRef} className="ambient-canvas" />
      <div className="ambient-vignette" />
    </div>
  );
};
