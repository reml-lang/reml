from math import sqrt

LIGHT = (-2 / 3, 1 / 3, 2 / 3)
TONES = ".:-=+*#%@"


def dot(a, b):
    return sum(u * v for u, v in zip(a, b))


def shade(x, y):
    r2 = x * x + y * y
    if r2 > 1:
        return " "
    normal = (x, y, sqrt(1 - r2))
    brightness = min(1, max(0, dot(normal, LIGHT)))
    index = int(brightness * (len(TONES) - 1) + 0.5)
    return TONES[index]


def main():
    for row in range(-10, 11):
        y = -row / 10
        print("".join(shade(col / 20, y) for col in range(-20, 21)))


if __name__ == "__main__":
    main()
