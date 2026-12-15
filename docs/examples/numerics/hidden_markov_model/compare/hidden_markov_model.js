const initial = [0.6, 0.4];
const transition = [[0.8, 0.2], [0.2, 0.8]];
const emission = [[0.8, 0.2], [0.2, 0.8]];

function bestState(count, scoreAt) {
  let best = 0;
  let bestScore = scoreAt(best);
  for (let state = 1; state < count; state++) {
    const score = scoreAt(state);
    if (score > bestScore) {
      best = state;
      bestScore = score;
    }
  }
  return [best, bestScore];
}

function viterbi(observations) {
  const days = observations.length;
  if (days === 0) return [new Int32Array(0), 1.0];

  const count = initial.length;
  let scores = Float64Array.from(initial, (p, state) => p * emission[state][observations[0]]);
  let nextScores = new Float64Array(count);
  const previous = new Int32Array(days * count);

  for (let day = 1; day < days; day++) {
    for (let state = 0; state < count; state++) {
      const [origin, score] = bestState(count, (from) => scores[from] * transition[from][state]);
      nextScores[state] = score * emission[state][observations[day]];
      previous[day * count + state] = origin;
    }
    [scores, nextScores] = [nextScores, scores];
  }

  const [finalState, probability] = bestState(count, (state) => scores[state]);
  let state = finalState;
  const path = new Int32Array(days);
  for (let day = days - 1; day > 0; day--) {
    path[day] = state;
    state = previous[day * count + state];
  }
  path[0] = state;
  return [path, probability];
}

const observations = [1, 1, 0, 1, 1, 0, 0];
const weather = ["晴れ", "雨"];
const umbrella = ["なし", "あり"];
const [path, probability] = viterbi(observations);
for (const [day, observed] of observations.entries()) {
  console.log(`${day + 1}日目 傘=${umbrella[observed]} 推定=${weather[path[day]]}`);
}
console.log(`経路と観測の同時確率 ${probability.toFixed(10)}`);
