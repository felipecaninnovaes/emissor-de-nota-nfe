-- Tributação no produto e crédito do ICMS no Simples no emitente (spec 0013; ADR 0013). Só colunas
-- novas; nada existente muda. Os produtos gravados ficam com os valores que a nota usava até aqui
-- (R9): origem 0, CFOP 5102/6102, CSOSN 102, IBS/CBS 000/000001, sem CST do ICMS nem cBenef.

-- Origem da mercadoria (`orig`), de 0 a 8.
ALTER TABLE produto ADD COLUMN orig INTEGER NOT NULL DEFAULT 0 CHECK (orig BETWEEN 0 AND 8);
-- CFOP dentro de SP (5xxx) e para fora de SP (6xxx).
ALTER TABLE produto ADD COLUMN cfop_interno TEXT NOT NULL DEFAULT '5102'
    CHECK (cfop_interno GLOB '5[0-9][0-9][0-9]');
ALTER TABLE produto ADD COLUMN cfop_interestadual TEXT NOT NULL DEFAULT '6102'
    CHECK (cfop_interestadual GLOB '6[0-9][0-9][0-9]');
-- ICMS do Simples Nacional. O produto novo do Regime Normal fica sem.
ALTER TABLE produto ADD COLUMN csosn TEXT DEFAULT '102'
    CHECK (csosn IN ('101', '102', '103', '300', '400'));
-- ICMS do Regime Normal: CST e os percentuais que ele usa (décimos de milésimo de ponto
-- percentual, de 0 a 100%). O que o CST não usa fica vazio.
ALTER TABLE produto ADD COLUMN cst_icms TEXT CHECK (cst_icms IN ('00', '20', '40', '41', '50', '51', '90'));
ALTER TABLE produto ADD COLUMN p_icms_e4 INTEGER CHECK (p_icms_e4 BETWEEN 0 AND 1000000);
ALTER TABLE produto ADD COLUMN p_red_bc_e4 INTEGER CHECK (p_red_bc_e4 BETWEEN 0 AND 1000000);
ALTER TABLE produto ADD COLUMN p_dif_e4 INTEGER CHECK (p_dif_e4 BETWEEN 0 AND 1000000);
-- Código de benefício fiscal: 8 ou 10 caracteres, ou SEM CBENEF.
ALTER TABLE produto ADD COLUMN c_benef TEXT CHECK (length(c_benef) IN (8, 10));
-- IBS/CBS do item: CST, `cClassTrib` e, com o CST 200, a redução da alíquota (maior que 0 e menor
-- que 100%).
ALTER TABLE produto ADD COLUMN cst_ibs_cbs TEXT NOT NULL DEFAULT '000' CHECK (cst_ibs_cbs IN ('000', '200', '410'));
ALTER TABLE produto ADD COLUMN c_class_trib TEXT NOT NULL DEFAULT '000001'
    CHECK (c_class_trib GLOB '[0-9][0-9][0-9][0-9][0-9][0-9]');
ALTER TABLE produto ADD COLUMN p_red_aliq_e4 INTEGER CHECK (p_red_aliq_e4 > 0 AND p_red_aliq_e4 < 1000000);

-- Percentual de crédito do ICMS no Simples (`pCredSN`, R15), vazio até a pessoa informar, e a data
-- da última mudança (RFC 3339 em UTC), para o aviso da revisão.
ALTER TABLE empresa ADD COLUMN p_cred_sn_e4 INTEGER CHECK (p_cred_sn_e4 BETWEEN 0 AND 1000000);
ALTER TABLE empresa ADD COLUMN p_cred_sn_alterado_em TEXT;
