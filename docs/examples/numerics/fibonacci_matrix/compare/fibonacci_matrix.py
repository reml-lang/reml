def dot(a, b):
    return sum(x * y for x, y in zip(a, b))


def multiply(a, b):
    columns = tuple(zip(*b))
    return tuple(tuple(dot(row, col) for col in columns) for row in a)


def matrix_power(factor, exponent):
    product = ((1, 0), (0, 1))
    while exponent > 0:
        if exponent & 1:
            product = multiply(product, factor)
        exponent >>= 1
        if exponent > 0:
            factor = multiply(factor, factor)
    return product


def fibonacci(n):
    if not 0 <= n <= 92:
        return None
    if n == 0:
        return 0
    return matrix_power(((1, 1), (1, 0)), n - 1)[0][0]


def main():
    for n in (0, 1, 2, 10, 20, 50, 92, 93):
        value = fibonacci(n)
        if value is None:
            print(f"F({n}) は int の計算範囲外です")
        else:
            print(f"F({n}) = {value}")


if __name__ == "__main__":
    main()
