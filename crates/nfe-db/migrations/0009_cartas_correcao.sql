-- Carta de correção (CC-e) no app (spec 0006). Só cria tabelas, no molde de `cancelamento` (ADR 0010).
--
-- Cada pedido de CC-e (evento 110110) é uma linha. Uma nota tem até 20 cartas registradas, numeradas
-- por `nSeqEvento` (registradas + 1); um pedido rejeitado não conta e deixa a mesma sequência livre.
-- Um pedido `enviando` que sobra na abertura do cofre vira `incerto`, e o `incerto` só se resolve
-- pela consulta da chave, nunca por reenvio. A nota segue "autorizada" ou "cancelada".

CREATE TABLE carta_correcao (
    id            INTEGER PRIMARY KEY,
    nota_id       INTEGER NOT NULL REFERENCES nota (id),
    criado_em     TEXT NOT NULL,
    n_seq_evento  INTEGER NOT NULL CHECK (n_seq_evento BETWEEN 1 AND 20),
    -- Só aqui, no banco cifrado: nunca na auditoria nem no log.
    correcao      TEXT NOT NULL,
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

-- No máximo uma carta viva (enviando, incerta ou registrada) por sequência da nota.
CREATE UNIQUE INDEX carta_correcao_viva_por_sequencia
    ON carta_correcao (nota_id, n_seq_evento) WHERE situacao <> 'rejeitado';

-- No máximo um pedido de CC-e sem resposta por nota.
CREATE UNIQUE INDEX carta_correcao_pendente_por_nota
    ON carta_correcao (nota_id) WHERE situacao IN ('enviando', 'incerto');

CREATE TABLE carta_correcao_xml (
    id                INTEGER PRIMARY KEY,
    carta_correcao_id INTEGER NOT NULL REFERENCES carta_correcao (id),
    tipo              TEXT NOT NULL
        CHECK (tipo IN ('evento', 'envio-ret', 'consulta-ret', 'procEventoNFe')),
    xml               TEXT NOT NULL,
    gravado_em        TEXT NOT NULL
);

CREATE INDEX carta_correcao_xml_por_carta ON carta_correcao_xml (carta_correcao_id, tipo);
