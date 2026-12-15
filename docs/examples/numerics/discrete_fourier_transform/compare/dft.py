import cmath
from math import tau


def dft(samples: list[complex]) -> list[complex]:
    size = len(samples)
    spectrum = []
    for k in range(size):
        step = -tau * k / size
        coefficient = sum(
            sample * cmath.exp(1j * step * n)
            for n, sample in enumerate(samples)
        )
        spectrum.append(coefficient)
    return spectrum


def main() -> None:
    samples = [1 + 0j, 2 + 0j, 3 + 0j, 4 + 0j]
    for k, value in enumerate(dft(samples)):
        print(f"X[{k}] = ({value.real:.6f}, {value.imag:.6f})")


if __name__ == "__main__":
    main()
