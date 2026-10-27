extends SceneTree

func _initialize() -> void:
	_run.call_deferred()

func _run() -> void:
	var scene: Node = load("res://assets/main/main.tscn").instantiate()
	scene.get_node("Background/VSplitContainer/TabContainer/Interface/RunningInterfaces").setup.discovery_enabled = false
	root.add_child(scene)
	current_scene = scene
	var table: TransmitTable = scene.get_node("Background/VSplitContainer/TabContainer/Transmit/TransmitTable")
	assert(table.pause_button.connect_interface(OS.get_environment("CYDERVIS_BENCH_INTERFACE")))
	await create_timer(0.25).timeout
	var seconds := float(OS.get_environment("CYDERVIS_BENCH_SECONDS")) if OS.has_environment("CYDERVIS_BENCH_SECONDS") else 2.0
	var periods: Array = JSON.parse_string(OS.get_environment("CYDERVIS_BENCH_PERIODS")) if OS.has_environment("CYDERVIS_BENCH_PERIODS") else [1, 5, 10, 20]
	for period in periods:
		table.add_new_send_entry()
		var entry: TransmitTable.TransmitTableEntry = table.send_entries.back()
		entry._can_id_box.text = "%X" % (0x100 + period)
		entry._cycle_time_box.text = str(period)
		entry._data_box.text = "01 02 03"
		entry._check_box.button_pressed = true
		await create_timer(seconds).timeout
		entry._check_box.button_pressed = false
		assert(not entry._scheduled)
		await create_timer(0.25).timeout
	table.add_new_send_entry()
	var shot: TransmitTable.TransmitTableEntry = table.send_entries.back()
	shot._can_id_box.text = "200"
	shot._data_box.text = "01 02 03"
	for activation in 2:
		shot._check_box.button_pressed = true
		await create_timer(0.2).timeout
		assert(not shot.sending())
	table.add_new_send_entry()
	var cyclic: TransmitTable.TransmitTableEntry = table.send_entries.back()
	cyclic._can_id_box.text = "300"
	cyclic._data_box.text = "01 02 03"
	cyclic._cycle_time_box.text = "5"
	cyclic._check_box.button_pressed = true
	await create_timer(0.2).timeout
	assert(cyclic._scheduled)
	table.pause_button.close_connection()
	assert(not cyclic._scheduled and cyclic.sending())
	await create_timer(0.2).timeout
	assert(table.pause_button.connect_interface(OS.get_environment("CYDERVIS_BENCH_INTERFACE")))
	await create_timer(0.2).timeout
	assert(cyclic._scheduled)
	table.pause_button.close_connection()
	scene.queue_free()
	await process_frame
	print("Cycle benchmark passed")
	quit()
