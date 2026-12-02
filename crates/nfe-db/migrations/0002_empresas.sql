-- Empresas emitentes. Como no Emissor de NFS-e (ADR 0007), o dado público e único por documento
-- fica em `pessoa`, para o destinatário usar a mesma tabela depois; o que é só do emitente fica em
-- `empresa`. Empresa nunca é apagada: é desativada.

CREATE TABLE pessoa (
    id               INTEGER PRIMARY KEY,
    tipo             TEXT NOT NULL CHECK (tipo IN ('cnpj', 'cpf')),
    documento        TEXT NOT NULL UNIQUE,
    nome             TEXT NOT NULL,
    nome_fantasia    TEXT,
    logradouro       TEXT,
    numero           TEXT,
    complemento      TEXT,
    bairro           TEXT,
    codigo_municipio TEXT,
    municipio        TEXT,
    uf               TEXT,
    cep              TEXT,
    telefone         TEXT,
    email            TEXT,
    -- 'manual' ou de onde veio o preenchimento (ex.: 'brasilapi').
    fonte            TEXT NOT NULL DEFAULT 'manual',
    atualizado_em    TEXT NOT NULL
);

CREATE TABLE empresa (
    id        INTEGER PRIMARY KEY,
    pessoa_id INTEGER NOT NULL UNIQUE REFERENCES pessoa (id),
    ie        TEXT NOT NULL,
    crt       INTEGER NOT NULL CHECK (crt BETWEEN 1 AND 4),
    -- Nesta fase só homologação (spec 0002); Produção entra com spec e migração próprias.
    ambiente  TEXT NOT NULL DEFAULT 'homologacao' CHECK (ambiente = 'homologacao'),
    ativa     INTEGER NOT NULL DEFAULT 1,
    criado_em TEXT NOT NULL
);
