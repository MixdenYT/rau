def es_primo(n):
    if n < 2:
        return False
    d = 2
    while d * d <= n:
        if n % d == 0:
            return False
        d += 1
    return True

total = 0
for n in range(200000):
    if es_primo(n):
        total += 1
print(total)
