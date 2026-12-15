function evaluate(coefficients, [x, y]) {
    let re = 0;
    let im = 0;
    for (const a of coefficients) {
        [re, im] = [re * x - im * y + a, re * y + im * x];
    }
    return [re, im];
}

function derivativeBound(coefficients, radius) {
    let valueBound = 0;
    let slopeBound = 0;
    for (const a of coefficients) {
        slopeBound = slopeBound * radius + valueBound;
        valueBound = valueBound * radius + Math.abs(a);
    }
    return slopeBound;
}

function rayCrossing([ax, ay], [bx, by]) {
    const cross = ax * by - ay * bx;
    if (ay <= 0 && by > 0 && cross > 0) {
        return 1;
    }
    if (ay > 0 && by <= 0 && cross < 0) {
        return -1;
    }
    return 0;
}

function countZeros(coefficients, radius, samples) {
    if (!(radius > 0) || !Number.isSafeInteger(samples) || samples < 3) {
        return null;
    }

    const step = 2 * Math.PI / samples;
    const margin = 1.25 * step * radius * derivativeBound(coefficients, radius);
    const first = evaluate(coefficients, [radius, 0]);
    let current = first;
    let turns = 0;
    for (let k = 1; k <= samples; k++) {
        const [re, im] = current;
        if (!(Math.hypot(re, im) > margin)) {
            return null;
        }
        const angle = step * k;
        const next = k === samples
            ? first
            : evaluate(coefficients, [radius * Math.cos(angle), radius * Math.sin(angle)]);
        turns += rayCrossing(current, next);
        current = next;
    }
    return turns;
}

const coefficients = [1, 0, -3, 2];
for (const [radius, samples] of [[0.5, 32], [1.0, 32], [1.7, 96], [2.0, 64], [3.5, 48]]) {
    const count = countZeros(coefficients, radius, samples);
    const label = `半径 ${radius.toFixed(1)}`;
    console.log(count === null ? `${label} の零点数は判定できません` : `${label} の零点数 = ${count}`);
}
