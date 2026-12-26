def handle(input, conn, objects):
    objects["signal"].notify()
    return {"ok": True}
