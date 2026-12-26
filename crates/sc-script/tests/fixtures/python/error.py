def handle(input, conn, objects):
    if input["mode"] == "raise":
        raise ValueError("handle failure")
    if input["mode"] == "nonjson":
        return {"bad": object()}
    return {"ok": True}
