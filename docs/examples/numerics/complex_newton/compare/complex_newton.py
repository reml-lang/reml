import math


def solve(z: complex, max_steps: int) -> tuple[complex, int]:
    for steps in range(max_steps + 1):
        z2 = z * z
        value = z2 * z - 1
        if abs(value) <= 1e-12:
            return z, steps
        if steps == max_steps:
            break

        derivative = 3 * z2
        if derivative == 0:
            raise ArithmeticError("導関数がゼロです")
        correction = value / derivative
        if not (math.isfinite(correction.real) and math.isfinite(correction.imag)):
            raise ArithmeticError("補正量が有限値になりませんでした")
        z -= correction

    raise ArithmeticError("反復上限に達しました")


def main() -> None:
    cases = [(2 + 0j, 30), (-0.5 + 1j, 30), (-0.5 - 1j, 30), (0j, 30), (2 + 0j, 1)]
    for start, limit in cases:
        label = f"({start.real:g}, {start.imag:g}) 上限 {limit} 回"
        try:
            root, steps = solve(start, limit)
            print(f"{label} → ({root.real:.10f}, {root.imag:.10f})（{steps} 回）")
        except ArithmeticError as error:
            print(f"{label} → {error}")


if __name__ == "__main__":
    main()
