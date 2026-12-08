const CREATE_STATEMENTS: &[&str] = &[
    "CREATE TABLE conformance_items(id INTEGER PRIMARY KEY,label TEXT NOT NULL,score INTEGER,ratio REAL NOT NULL)",
    "CREATE TABLE conformance_pairs(tenant TEXT,sequence INTEGER,payload BLOB,PRIMARY KEY(tenant,sequence))",
    "CREATE TABLE conformance_generated(id INTEGER PRIMARY KEY,label TEXT NOT NULL)",
];
