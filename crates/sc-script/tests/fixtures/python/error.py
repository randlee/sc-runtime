def handle(input, conn, objects):
    if input["mode"] == "raise":
        raise ValueError("handle failure")
    if input["mode"] == "nonjson":
        return {"bad": object()}
    if input["mode"] == "bad_input":
        raise ValueError("bad input")
    return {"ok": True}
