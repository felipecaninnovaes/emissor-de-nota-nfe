-- Responsável técnico (spec 0003, R1) e série e numeração por emitente (R2).

-- Configuração única do app: uma linha só (id = 1), que vale para todos os emitentes. O CSRT fica
-- no banco cifrado e nunca vai para a auditoria.
CREATE TABLE responsavel_tecnico (
    id            INTEGER PRIMARY KEY CHECK (id = 1),
    cnpj          TEXT NOT NULL,
    contato       TEXT NOT NULL,
    email         TEXT NOT NULL,
    fone          TEXT NOT NULL,
    id_csrt       TEXT,
    csrt          TEXT,
    atualizado_em TEXT NOT NULL,
    CHECK ((id_csrt IS NULL) = (csrt IS NULL))
);

-- Uma série por emitente nesta fatia. O próximo número só sobe e é reservado junto com a NF-e
-- assinada (ADR 0009).
ALTER TABLE empresa ADD COLUMN serie INTEGER NOT NULL DEFAULT 1 CHECK (serie BETWEEN 0 AND 889);
ALTER TABLE empresa ADD COLUMN proximo_numero INTEGER NOT NULL DEFAULT 1
    CHECK (proximo_numero BETWEEN 1 AND 999999999);
