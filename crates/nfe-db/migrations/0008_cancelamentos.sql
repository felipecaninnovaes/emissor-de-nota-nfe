-- Cancelamento de NF-e no app (spec 0005; ADR 0010). Só cria tabelas: `nota` não muda.
--
-- Cada pedido de cancelamento (evento 110111, `nSeqEvento` 1) é uma linha. A nota com um pedido
-- `registrado` é lida como "cancelada" pelo `nfe-db`; `nota.situacao` continua `autorizada`. Um
-- pedido `enviando` que sobra na abertura do cofre vira `incerto` (o app fechou no envio), e o
-- `incerto` só se resolve pela consulta da chave, nunca por reenvio.

CREATE TABLE cancelamento (
    id            INTEGER PRIMARY KEY,
    nota_id       INTEGER NOT NULL REFERENCES nota (id),
    criado_em     TEXT NOT NULL,
    n_seq_evento  INTEGER NOT NULL DEFAULT 1,
    -- Só aqui, no banco cifrado: nunca na auditoria nem no log.
    justificativa TEXT NOT NULL,
    situacao      TEXT NOT NULL
        CHECK (situacao IN ('enviando', 'registrado', 'rejeitado', 'incerto')),
    c_stat        INTEGER,
    x_motivo      TEXT,
    -- `nProt` do evento registrado.
    protocolo     TEXT,
    dh_reg_evento TEXT,
    -- Tipo da falha de comunicação, quando não houve `cStat`.
    falha         TEXT,
    atualizado_em TEXT NOT NULL
);

-- No máximo um pedido vivo (enviando, incerto ou registrado) por nota.
CREATE UNIQUE INDEX cancelamento_vivo_por_nota ON cancelamento (nota_id) WHERE situacao <> 'rejeitado';

CREATE TABLE cancelamento_xml (
    id              INTEGER PRIMARY KEY,
    cancelamento_id INTEGER NOT NULL REFERENCES cancelamento (id),
    tipo            TEXT NOT NULL
        CHECK (tipo IN ('evento', 'envio-ret', 'consulta-ret', 'procEventoNFe')),
    xml             TEXT NOT NULL,
    gravado_em      TEXT NOT NULL
);

CREATE INDEX cancelamento_xml_por_cancelamento ON cancelamento_xml (cancelamento_id, tipo);
