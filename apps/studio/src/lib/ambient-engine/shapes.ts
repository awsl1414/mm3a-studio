export function drawFourPointStar(ctx: CanvasRenderingContext2D, r: number): void {
  const inner = r * 0.28;
  ctx.beginPath();
  for (let i = 0; i < 8; i++) {
    const angle = (Math.PI / 4) * i;
    const rad = i % 2 === 0 ? r : inner;
    const px = Math.cos(angle) * rad;
    const py = Math.sin(angle) * rad;
    if (i === 0) ctx.moveTo(px, py);
    else ctx.lineTo(px, py);
  }
  ctx.closePath();
}

export function drawSnowCrystal(
  ctx: CanvasRenderingContext2D,
  r: number,
  color: string,
  secondaryColor: string,
): void {
  ctx.strokeStyle = color;
  ctx.lineWidth = Math.max(0.85, r * 0.13);
  ctx.lineCap = 'round';
  for (let arm = 0; arm < 6; arm++) {
    ctx.save();
    ctx.rotate((Math.PI / 3) * arm);
    ctx.beginPath();
    ctx.moveTo(0, 0);
    ctx.lineTo(0, -r);
    const b1 = r * 0.48;
    const bl1 = r * 0.28;
    ctx.moveTo(0, -b1);
    ctx.lineTo(-bl1, -b1 - bl1 * 0.72);
    ctx.moveTo(0, -b1);
    ctx.lineTo(bl1, -b1 - bl1 * 0.72);
    const b2 = r * 0.74;
    const bl2 = r * 0.19;
    ctx.moveTo(0, -b2);
    ctx.lineTo(-bl2, -b2 - bl2 * 0.72);
    ctx.moveTo(0, -b2);
    ctx.lineTo(bl2, -b2 - bl2 * 0.72);
    ctx.stroke();
    ctx.restore();
  }
  ctx.fillStyle = secondaryColor;
  ctx.beginPath();
  ctx.arc(0, 0, Math.max(0.9, r * 0.14), 0, Math.PI * 2);
  ctx.fill();
}

export function drawSakuraPetalShape(
  ctx: CanvasRenderingContext2D,
  r: number,
  color: string,
  secondaryColor: string,
): void {
  const grad = ctx.createLinearGradient(0, -r, 0, r);
  grad.addColorStop(0, secondaryColor);
  grad.addColorStop(1, color);
  ctx.fillStyle = grad;
  ctx.beginPath();
  ctx.moveTo(0, r * 0.92);
  ctx.bezierCurveTo(-r * 0.88, r * 0.32, -r * 0.82, -r * 0.72, -r * 0.24, -r * 0.92);
  ctx.lineTo(0, -r * 0.62);
  ctx.lineTo(r * 0.24, -r * 0.92);
  ctx.bezierCurveTo(r * 0.82, -r * 0.72, r * 0.88, r * 0.32, 0, r * 0.92);
  ctx.closePath();
  ctx.fill();
}

export function drawMusicNoteShape(
  ctx: CanvasRenderingContext2D,
  s: number,
  color: string,
  noteStyle?: 'eighth' | 'beamed',
): void {
  ctx.fillStyle = color;
  ctx.strokeStyle = color;
  ctx.lineCap = 'round';
  ctx.lineJoin = 'round';
  ctx.lineWidth = Math.max(1.2, s * 0.15);
  if (noteStyle === 'beamed') {
    ctx.beginPath();
    ctx.ellipse(-s * 0.38, s * 0.34, s * 0.25, s * 0.18, -0.35, 0, Math.PI * 2);
    ctx.ellipse(s * 0.32, s * 0.2, s * 0.25, s * 0.18, -0.35, 0, Math.PI * 2);
    ctx.fill();
    ctx.beginPath();
    ctx.moveTo(-s * 0.16, s * 0.28);
    ctx.lineTo(-s * 0.16, -s * 0.56);
    ctx.lineTo(s * 0.54, -s * 0.72);
    ctx.lineTo(s * 0.54, s * 0.14);
    ctx.stroke();
    return;
  }
  ctx.beginPath();
  ctx.ellipse(-s * 0.12, s * 0.34, s * 0.27, s * 0.19, -0.35, 0, Math.PI * 2);
  ctx.fill();
  ctx.beginPath();
  ctx.moveTo(s * 0.1, s * 0.26);
  ctx.lineTo(s * 0.1, -s * 0.64);
  ctx.quadraticCurveTo(s * 0.56, -s * 0.44, s * 0.44, -s * 0.04);
  ctx.stroke();
}

export function drawSoftHeartShape(
  ctx: CanvasRenderingContext2D,
  size: number,
  color: string,
  secondaryColor: string,
): void {
  const s = size * 0.55;
  const grad = ctx.createLinearGradient(0, -s, 0, s);
  grad.addColorStop(0, secondaryColor);
  grad.addColorStop(1, color);
  ctx.fillStyle = grad;
  ctx.beginPath();
  ctx.moveTo(0, s * 0.95);
  ctx.bezierCurveTo(-s * 1.35, s * 0.15, -s * 1.15, -s * 1.05, 0, -s * 0.32);
  ctx.bezierCurveTo(s * 1.15, -s * 1.05, s * 1.35, s * 0.15, 0, s * 0.95);
  ctx.closePath();
  ctx.fill();
}

export function drawSkyLanternShape(
  ctx: CanvasRenderingContext2D,
  s: number,
  color: string,
  secondaryColor: string,
): void {
  const glow = ctx.createRadialGradient(0, s * 0.1, 0, 0, 0, s * 1.9);
  glow.addColorStop(0, secondaryColor);
  glow.addColorStop(0.55, color);
  glow.addColorStop(1, 'rgba(255,255,255,0)');
  ctx.fillStyle = glow;
  ctx.beginPath();
  ctx.arc(0, 0, s * 1.9, 0, Math.PI * 2);
  ctx.fill();

  const body = ctx.createLinearGradient(0, -s * 0.72, 0, s * 0.65);
  body.addColorStop(0, color);
  body.addColorStop(1, secondaryColor);
  ctx.fillStyle = body;
  ctx.beginPath();
  ctx.moveTo(-s * 0.42, -s * 0.64);
  ctx.quadraticCurveTo(0, -s * 0.92, s * 0.42, -s * 0.64);
  ctx.lineTo(s * 0.32, s * 0.52);
  ctx.lineTo(-s * 0.32, s * 0.52);
  ctx.closePath();
  ctx.fill();
}

export function drawPaperPlaneShape(
  ctx: CanvasRenderingContext2D,
  s: number,
  color: string,
  secondaryColor: string,
): void {
  ctx.fillStyle = color;
  ctx.beginPath();
  ctx.moveTo(s, 0);
  ctx.lineTo(-s * 0.85, -s * 0.55);
  ctx.lineTo(-s * 0.45, 0.04 * s);
  ctx.closePath();
  ctx.fill();
  ctx.fillStyle = secondaryColor;
  ctx.globalAlpha = 0.78;
  ctx.beginPath();
  ctx.moveTo(s, 0);
  ctx.lineTo(-s * 0.45, 0.04 * s);
  ctx.lineTo(-s * 0.62, s * 0.52);
  ctx.closePath();
  ctx.fill();
}

export function drawLeafShape(
  ctx: CanvasRenderingContext2D,
  r: number,
  color: string,
  secondaryColor: string,
  slender: boolean,
): void {
  const widthFactor = slender ? 0.24 : 0.44;
  const grad = ctx.createLinearGradient(-r, 0, r, 0);
  grad.addColorStop(0, color);
  grad.addColorStop(1, secondaryColor);
  ctx.fillStyle = grad;
  ctx.beginPath();
  ctx.moveTo(-r, 0);
  ctx.quadraticCurveTo(0, -r * widthFactor * 2, r, 0);
  ctx.quadraticCurveTo(0, r * widthFactor * 2, -r, 0);
  ctx.closePath();
  ctx.fill();
  ctx.strokeStyle = secondaryColor;
  ctx.lineWidth = Math.max(0.7, r * 0.08);
  ctx.beginPath();
  ctx.moveTo(-r * 0.85, 0);
  ctx.lineTo(r * 0.8, 0);
  ctx.stroke();
}

export function drawOsmanthusShape(
  ctx: CanvasRenderingContext2D,
  r: number,
  color: string,
  secondaryColor: string,
): void {
  ctx.fillStyle = color;
  for (let i = 0; i < 4; i++) {
    ctx.save();
    ctx.rotate((Math.PI / 2) * i);
    ctx.beginPath();
    ctx.ellipse(0, -r * 0.44, r * 0.26, r * 0.44, 0, 0, Math.PI * 2);
    ctx.fill();
    ctx.restore();
  }
  ctx.fillStyle = secondaryColor;
  ctx.beginPath();
  ctx.arc(0, 0, r * 0.18, 0, Math.PI * 2);
  ctx.fill();
}
