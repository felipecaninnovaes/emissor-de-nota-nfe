-- Certificados A1 por empresa, como no Emissor de NFS-e (ADR 0007): o .pfx e a senha vão cifrados
-- com AES-256-GCM pelo cofre, com contexto (AAD) amarrado à empresa e ao thumbprint. Há histórico,
-- com no máximo um certificado ativo por empresa.

CREATE TABLE certificado (
    id            INTEGER PRIMARY KEY,
    empresa_id    INTEGER NOT NULL REFERENCES empresa (id),
    pfx_cifrado   BLOB NOT NULL,
    senha_cifrada BLOB NOT NULL,
    thumbprint    TEXT NOT NULL,
    titular       TEXT NOT NULL,
    emissor       TEXT NOT NULL,
    valido_de     TEXT NOT NULL,
    valido_ate    TEXT NOT NULL,
    ativo         INTEGER NOT NULL DEFAULT 0,
    importado_em  TEXT NOT NULL,
    UNIQUE (empresa_id, thumbprint)
);

CREATE UNIQUE INDEX certificado_um_ativo ON certificado (empresa_id) WHERE ativo = 1;
