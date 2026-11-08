# Criba de Eratóstenes sobre una lista de booleanos, y suma de una lista de enteros.
limite = 5000000
es_primo = []
for i in range(limite + 1):
    es_primo.append(True)
es_primo[0] = False
es_primo[1] = False
i = 2
while i * i <= limite:
    if es_primo[i]:
        j = i * i
        while j <= limite:
            es_primo[j] = False
            j += i
    i += 1

cuenta = 0
for esprimo in es_primo:
    if esprimo:
        cuenta += 1
print(cuenta)

numeros = []
for k in range(1000000):
    numeros.append(k % 1000)
suma = 0
for v in numeros:
    suma += v
print(suma)
