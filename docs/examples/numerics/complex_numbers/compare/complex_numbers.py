def show(label: str, value: complex) -> None:
    sign = "-" if value.imag < 0 else "+"
    print(f"{label} = {value.real:g} {sign} {abs(value.imag):g}i")


def show_quotient(label: str, z: complex, w: complex) -> None:
    try:
        value = z / w
    except ZeroDivisionError:
        print(f"{label} は未定義です")
    else:
        show(label, value)


z = 3 + 4j
w = 1 - 2j

show("z", z)
show("w", w)
show("z + w", z + w)
show("z - w", z - w)
show("z * w", z * w)
show_quotient("z / w", z, w)
show("conj(z)", z.conjugate())
print(f"|z|^2 = {abs(z) ** 2:g}")
show_quotient("z / 0", z, 0j)
