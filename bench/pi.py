def pi(n):
    suma = 0.0
    signo = 1.0
    for i in range(n):
        suma += signo / (2 * i + 1)
        signo = -signo
    return 4.0 * suma

print(pi(5000000))
