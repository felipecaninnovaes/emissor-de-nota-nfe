-- Notas emitidas no app (spec 0003, R7 a R11; ADR 0009). Os XMLs ficam só aqui, no banco cifrado.
--
-- Uma nota é um par (emitente, série, número) e tem uma ou mais tentativas: cada reenvio de uma
-- rejeitada é uma tentativa nova, com nova chave (cNF novo) e o mesmo número. `situacao` diz onde
-- a nota está; `enviando` que sobra na abertura do cofre vira `incerta` (o app fechou no envio).

CREATE TABLE nota (
    id                   INTEGER PRIMARY KEY,
    empresa_id           INTEGER NOT NULL REFERENCES empresa (id),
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
    UNIQUE (empresa_id, serie, numero)
);

CREATE INDEX nota_por_situacao ON nota (empresa_id, situacao);

CREATE TABLE tentativa (
    id        INTEGER PRIMARY KEY,
    nota_id   INTEGER NOT NULL REFERENCES nota (id),
    chave     TEXT NOT NULL UNIQUE,
    criada_em TEXT NOT NULL,
    c_stat    INTEGER,
    x_motivo  TEXT,
    -- Tipo da falha de comunicação, quando não houve `cStat`.
    falha     TEXT
);

CREATE TABLE nota_xml (
    id           INTEGER PRIMARY KEY,
    tentativa_id INTEGER NOT NULL REFERENCES tentativa (id),
    tipo         TEXT NOT NULL
        CHECK (tipo IN ('nfe', 'autorizacao-ret', 'recibo-ret', 'consulta-ret', 'procNFe')),
    xml          TEXT NOT NULL,
    gravado_em   TEXT NOT NULL
);

CREATE INDEX nota_xml_por_tentativa ON nota_xml (tentativa_id, tipo);
