class P:
    def __init__(self, x, nombre):
        self.x, self.nombre = x, nombre

ps = []
for i in range(2000):
    ps.append(P(i * 1.0, "p"))
total = 0.0
n = ""
for vuelta in range(2000):
    for p in ps:
        total += p.x
        n = p.nombre
print(total, n)
