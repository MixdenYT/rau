# Saca capturas de una escena del juego y sale. Lo usa tools/kit/captura.sh; no hace falta tocarlo.
#   godot --path . --rendering-driver opengl3 --script res://tools/kit/captura.gd -- res://escena.tscn salida.png 2.0 3
# Argumentos: escena, PNG de salida, segundos antes de la primera captura, número de capturas (una cada medio segundo).
extends SceneTree

var _salida := ""
var _espera := 2.0
var _total := 1
var _hechas := 0
var _tiempo := 0.0


func _initialize() -> void:
	var args := OS.get_cmdline_user_args()
	if args.size() < 2:
		printerr("uso: -- res://escena.tscn salida.png [segundos] [capturas]")
		quit(1)
		return
	var recurso = load(args[0])
	if recurso == null or not recurso is PackedScene:
		printerr("No pude cargar la escena: ", args[0])
		quit(1)
		return
	_salida = args[1]
	if args.size() > 2:
		_espera = float(args[2])
	if args.size() > 3:
		_total = maxi(1, int(args[3]))
	root.add_child(recurso.instantiate())


func _process(delta: float) -> bool:
	_tiempo += delta
	if _tiempo >= _espera + _hechas * 0.5:
		var ruta := _salida if _total == 1 else _salida.get_basename() + "_%d.png" % (_hechas + 1)
		var err := root.get_viewport().get_texture().get_image().save_png(ruta)
		if err != OK:
			printerr("No pude guardar la captura en ", ruta)
			quit(1)
			return true
		print("Captura: ", ruta)
		_hechas += 1
		if _hechas >= _total:
			quit(0)
			return true
	return false
