TOKEN = "basic"


def handle(input, conn, objects):
    return {
        "n": input["n"] + 1,
        "value": objects["state"].value,
        "no_conn": conn is None,
    }
