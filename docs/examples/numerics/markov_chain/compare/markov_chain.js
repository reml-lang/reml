const weather = ["晴れ", "曇り", "雨"];
const weights = [
  [6, 2, 0],
  [2, 4, 2],
  [1, 3, 4],
];

function* splitMix64(seed) {
  let state = seed;
  while (true) {
    state = BigInt.asUintN(64, state + 0x9e3779b97f4a7c15n);
    let word = BigInt.asUintN(64, (state ^ (state >> 30n)) * 0xbf58476d1ce4e5b9n);
    word = BigInt.asUintN(64, (word ^ (word >> 27n)) * 0x94d049bb133111ebn);
    yield word ^ (word >> 31n);
  }
}

function nextState(row, draw) {
  let cumulative = 0;
  const candidate = row.findIndex((weight) => {
    cumulative += weight;
    return draw < cumulative;
  });
  if (candidate < 0) throw new RangeError("遷移の重みの合計が足りません");
  return candidate;
}

const rng = splitMix64(1n);
let state = 0;
console.log(`0日目 ${weather[state]}`);

for (let day = 1; day <= 12; day++) {
  const draw = Number(rng.next().value >> 61n);
  state = nextState(weights[state], draw);
  console.log(`${day}日目 ${weather[state]}`);
}
