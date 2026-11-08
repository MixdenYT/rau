class Bandada:
    def __init__(self):
        self.xs, self.ys, self.vx, self.vy = [], [], [], []

    def paso(self):
        n = len(self.xs)
        for i in range(n):
            cx = cy = 0.0
            vecinos = 0
            for j in range(n):
                dx = self.xs[j] - self.xs[i]
                dy = self.ys[j] - self.ys[i]
                if dx * dx + dy * dy < 2500.0:
                    cx = cx + dx
                    cy = cy + dy
                    vecinos += 1
            if vecinos > 0:
                self.vx[i] = self.vx[i] + cx / vecinos * 0.01
                self.vy[i] = self.vy[i] + cy / vecinos * 0.01
            self.xs[i] = self.xs[i] + self.vx[i]
            self.ys[i] = self.ys[i] + self.vy[i]

b = Bandada()
g = 12345
for k in range(400):
    g = (g * 1103515245 + 12345) % 2147483648
    b.xs.append(float(g % 800))
    g = (g * 1103515245 + 12345) % 2147483648
    b.ys.append(float(g % 600))
    b.vx.append(0.0)
    b.vy.append(0.0)
for paso in range(60):
    b.paso()
total = 0.0
for x in b.xs:
    total += x
print(round(total))
