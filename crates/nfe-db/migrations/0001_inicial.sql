-- Esquema inicial. SQL compatível com SQLite; datas em texto RFC 3339 UTC (ver `data_gravada`).
-- Tabelas copiadas do Emissor de NFS-e (ADR 0007).

CREATE TABLE configuracao (
    chave TEXT PRIMARY KEY,
    valor TEXT NOT NULL
);

-- Quem fez o quê. Nunca guarda senha, certificado nem XML completo.
CREATE TABLE auditoria (
    id         INTEGER PRIMARY KEY,
    quando     TEXT NOT NULL,
    acao       TEXT NOT NULL,
    empresa_id INTEGER,
    detalhe    TEXT
);
