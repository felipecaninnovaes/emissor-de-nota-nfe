-- Destinatários e produtos por emitente (spec 0003, R3 e R4). Nunca são apagados: são desativados
-- e reativados. O destinatário tem tabela própria (e não `pessoa`) porque é do emitente: o mesmo
-- documento pode existir em dois emitentes, com dados de cada um (plano 0003).

CREATE TABLE destinatario (
    id               INTEGER PRIMARY KEY,
    empresa_id       INTEGER NOT NULL REFERENCES empresa (id),
    tipo             TEXT NOT NULL CHECK (tipo IN ('cnpj', 'cpf')),
    documento        TEXT NOT NULL,
    nome             TEXT NOT NULL,
    ind_ie_dest      INTEGER NOT NULL CHECK (ind_ie_dest IN (1, 2, 9)),
    ie               TEXT,
    email            TEXT,
    telefone         TEXT,
    logradouro       TEXT NOT NULL,
    numero           TEXT NOT NULL,
    complemento      TEXT,
    bairro           TEXT NOT NULL,
    codigo_municipio TEXT NOT NULL,
    municipio        TEXT NOT NULL,
    -- Só venda interna nesta fatia.
    uf               TEXT NOT NULL CHECK (uf = 'SP'),
    cep              TEXT NOT NULL,
    ativo            INTEGER NOT NULL DEFAULT 1,
    criado_em        TEXT NOT NULL,
    atualizado_em    TEXT NOT NULL,
    UNIQUE (empresa_id, documento),
    CHECK ((ind_ie_dest = 1) = (ie IS NOT NULL))
);

CREATE TABLE produto (
    id            INTEGER PRIMARY KEY,
    empresa_id    INTEGER NOT NULL REFERENCES empresa (id),
    codigo        TEXT NOT NULL,
    descricao     TEXT NOT NULL,
    ncm           TEXT NOT NULL CHECK (length(ncm) = 8),
    unidade       TEXT NOT NULL,
    -- Preço unitário em décimos de milésimo (12,3456 = 123456).
    preco_e4      INTEGER NOT NULL CHECK (preco_e4 > 0),
    ativo         INTEGER NOT NULL DEFAULT 1,
    criado_em     TEXT NOT NULL,
    atualizado_em TEXT NOT NULL,
    UNIQUE (empresa_id, codigo)
);
