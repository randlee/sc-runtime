TOKEN = "gate"


def handle(input, conn, objects):
    objects["gate"].wait()
    return {"ok": True, "token": TOKEN}
