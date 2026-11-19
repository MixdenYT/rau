# Un bucle de juego: métodos pequeños (mover, distancia) llamados en cada vuelta.
class Bola:
    def __init__(self, x, y, vx, vy):
        self.x, self.y, self.vx, self.vy = x, y, vx, vy

def mover(b):
    b.x += b.vx
    b.y += b.vy
    if b.x < 0 or b.x > 1000:
        b.vx = -b.vx
    if b.y < 0 or b.y > 1000:
        b.vy = -b.vy

def dist(a, b):
    if a > b:
        return a - b
    return b - a

bolas = []
for i in range(100):
    bolas.append(Bola(i * 7 % 1000, i * 13 % 1000, i % 5 + 1, i % 3 + 1))
total = 0
for paso in range(20000):
    for b in bolas:
        mover(b)
        total += dist(b.x, b.y)
print(total)
