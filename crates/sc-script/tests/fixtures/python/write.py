def handle(input, conn, objects):
    conn.execute("BEGIN")
    conn.execute("UPDATE items SET value = 'after'")
    conn.execute("COMMIT")
    return {"ok": True}
