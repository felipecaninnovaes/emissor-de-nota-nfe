-- Produção na SEFAZ-SP (spec 0008; ADR 0011): ambiente por emitente, numeração por emitente e
-- ambiente, e a nota marcada com o ambiente em que foi emitida.
--
-- Roda numa só transação (sqlx), com as chaves estrangeiras ligadas. `defer_foreign_keys` adia a
-- conferência para o commit: o DROP de `nota` soma violações (as filhas apontam para ela) e a
-- reinserção com os mesmos `id` as desconta. Se sobrar alguma, o commit falha e nada muda.
PRAGMA defer_foreign_keys = ON;

-- O CHECK antigo só aceitava 'homologacao'. DROP COLUMN é permitido porque o CHECK é da própria
-- coluna; `empresa` não é recriada e as tabelas filhas não são tocadas.
ALTER TABLE empresa DROP COLUMN ambiente;
ALTER TABLE empresa ADD COLUMN ambiente TEXT NOT NULL DEFAULT 'homologacao'
    CHECK (ambiente IN ('homologacao', 'producao'));

-- Série e próximo número por emitente e ambiente. Linha ausente vale série 1, próximo número 1.
CREATE TABLE numeracao (
    empresa_id     INTEGER NOT NULL REFERENCES empresa (id),
    ambiente       TEXT NOT NULL CHECK (ambiente IN ('homologacao', 'producao')),
    serie          INTEGER NOT NULL CHECK (serie BETWEEN 0 AND 889),
    proximo_numero INTEGER NOT NULL CHECK (proximo_numero BETWEEN 1 AND 999999999),
    PRIMARY KEY (empresa_id, ambiente)
);

-- Até aqui todo emitente estava em homologação (o CHECK antigo garantia).
INSERT INTO numeracao (empresa_id, ambiente, serie, proximo_numero)
    SELECT id, 'homologacao', serie, proximo_numero FROM empresa;

ALTER TABLE empresa DROP COLUMN serie;
ALTER TABLE empresa DROP COLUMN proximo_numero;

-- `nota` é recriada: o UNIQUE de tabela não pode ser alterado no lugar. A tabela nova já nasce com
-- o nome final, então as referências de `tentativa`, `cancelamento` e `carta_correcao` continuam
-- valendo.
CREATE TABLE nota_copia AS SELECT * FROM nota;

DROP TABLE nota;

CREATE TABLE nota (
    id                   INTEGER PRIMARY KEY,
    empresa_id           INTEGER NOT NULL REFERENCES empresa (id),
    -- Ambiente da emissão: decide o `tpAmb` e o endereço da consulta e dos eventos (spec 0008, R6).
    ambiente             TEXT NOT NULL CHECK (ambiente IN ('homologacao', 'producao')),
    serie                INTEGER NOT NULL,
    numero               INTEGER NOT NULL,
    situacao             TEXT NOT NULL
        CHECK (situacao IN ('enviando', 'autorizada', 'denegada', 'rejeitada', 'incerta')),
    -- Só faz sentido na rejeitada: 0 quando o número foi consumido fora do app (539 alheia).
    reenviavel           INTEGER NOT NULL DEFAULT 0,
    destinatario_nome    TEXT NOT NULL,
    valor_total_centavos INTEGER NOT NULL,
    -- `dhEmi` da tentativa vigente.
    emitida_em           TEXT NOT NULL,
    -- Chave da tentativa vigente (a autorizada, quando houver).
    chave                TEXT NOT NULL,
    protocolo            TEXT,
    c_stat               INTEGER,
    x_motivo             TEXT,
    -- Formulário da emissão (JSON), para corrigir e reenviar a rejeitada.
    formulario           TEXT NOT NULL,
    atualizada_em        TEXT NOT NULL,
    UNIQUE (empresa_id, ambiente, serie, numero)
);

INSERT INTO nota (
    id, empresa_id, ambiente, serie, numero, situacao, reenviavel, destinatario_nome, valor_total_centavos,
    emitida_em, chave, protocolo, c_stat, x_motivo, formulario, atualizada_em
)
SELECT
    id, empresa_id, 'homologacao', serie, numero, situacao, reenviavel, destinatario_nome, valor_total_centavos,
    emitida_em, chave, protocolo, c_stat, x_motivo, formulario, atualizada_em
FROM nota_copia;

DROP TABLE nota_copia;

CREATE INDEX nota_por_situacao ON nota (empresa_id, ambiente, situacao);
