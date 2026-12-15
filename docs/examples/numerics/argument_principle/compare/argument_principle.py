from cmath import rect
from math import tau
from typing import Optional, Sequence


def evaluate(coefficients: Sequence[float], z: complex) -> complex:
    value = 0j
    for a in coefficients:
        value = value * z + a
    return value


def derivative_bound(coefficients: Sequence[float], radius: float) -> float:
    value_bound = slope_bound = 0.0
    for a in coefficients:
        slope_bound = slope_bound * radius + value_bound
        value_bound = value_bound * radius + abs(a)
    return slope_bound


def ray_crossing(a: complex, b: complex) -> int:
    cross = a.real * b.imag - a.imag * b.real
    if a.imag <= 0 < b.imag and cross > 0:
        return 1
    if b.imag <= 0 < a.imag and cross < 0:
        return -1
    return 0


def count_zeros(coefficients: Sequence[float], radius: float, samples: int) -> Optional[int]:
    if not (radius > 0) or samples < 3:
        return None

    step = tau / samples
    margin = 1.25 * step * radius * derivative_bound(coefficients, radius)
    first = evaluate(coefficients, complex(radius))
    current = first
    turns = 0
    for k in range(1, samples + 1):
        if not (abs(current) > margin):
            return None
        following = first if k == samples else evaluate(coefficients, rect(radius, step * k))
        turns += ray_crossing(current, following)
        current = following
    return turns


if __name__ == "__main__":
    coefficients = (1.0, 0.0, -3.0, 2.0)
    for radius, samples in ((0.5, 32), (1.0, 32), (1.7, 96), (2.0, 64), (3.5, 48)):
        count = count_zeros(coefficients, radius, samples)
        if count is None:
            print(f"半径 {radius:.1f} の零点数は判定できません")
        else:
            print(f"半径 {radius:.1f} の零点数 = {count}")
