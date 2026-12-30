import mido

nama = next(p for p in mido.get_output_names() if "loopMIDI" in p)

with mido.open_output(nama) as port:
    while True:
        note = input("Nomor note (q untuk keluar): ")
        if note == "q":
            break
        port.send(mido.Message("note_on", note=int(note), velocity=127))
        port.send(mido.Message("note_off", note=int(note)))