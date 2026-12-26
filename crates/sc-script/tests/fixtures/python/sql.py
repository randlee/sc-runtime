def handle(input, conn, objects):
    return {"rows": conn.execute(input["sql"]).fetchall()}
