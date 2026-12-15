// 複素数を [実部, 虚部] で表す。
function mul([a, b], [c, d]) {
  return [a * c - b * d, a * d + b * c];
}

function divide([a, b], [c, d]) {
  if (c === 0 && d === 0) throw new Error("導関数がゼロです");
  const denominator = c * c + d * d;
  const re = (a * c + b * d) / denominator;
  const im = (b * c - a * d) / denominator;
  if (!Number.isFinite(re) || !Number.isFinite(im)) {
    throw new Error("補正量が有限値になりませんでした");
  }
  return [re, im];
}

function solve(z, maxSteps) {
  for (let steps = 0; steps <= maxSteps; steps++) {
    const z2 = mul(z, z);
    const [re, im] = mul(z2, z);
    const value = [re - 1, im];
    if (Math.hypot(...value) <= 1e-12) return { root: z, steps };
    if (steps === maxSteps) break;

    const derivative = [3 * z2[0], 3 * z2[1]];
    const [dr, di] = divide(value, derivative);
    z = [z[0] - dr, z[1] - di];
  }
  throw new Error("反復上限に達しました");
}

const cases = [[2, 0, 30], [-0.5, 1, 30], [-0.5, -1, 30], [0, 0, 30], [2, 0, 1]];
for (const [re, im, limit] of cases) {
  const label = `(${re}, ${im}) 上限 ${limit} 回`;
  try {
    const { root: [x, y], steps } = solve([re, im], limit);
    console.log(`${label} → (${x.toFixed(10)}, ${y.toFixed(10)})（${steps} 回）`);
  } catch (error) {
    console.log(`${label} → ${error.message}`);
  }
}
