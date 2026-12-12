-- IBS e CBS de 2027 no Simples Nacional (spec 0012): alíquotas efetivas no emitente e código de
-- atividade (`cAtivSN`) no produto. Só colunas novas; nada existente muda.

-- Alíquotas efetivas em décimos de milésimo de ponto percentual (3,25% = 32500), de 0 a 100%.
-- Vazias até a pessoa informar; a emissão com as regras de 2027 exige as duas.
ALTER TABLE empresa ADD COLUMN p_ibs_sn_e4 INTEGER CHECK (p_ibs_sn_e4 BETWEEN 0 AND 1000000);
ALTER TABLE empresa ADD COLUMN p_cbs_sn_e4 INTEGER CHECK (p_cbs_sn_e4 BETWEEN 0 AND 1000000);
-- Última mudança de qualquer uma das duas (RFC 3339 em UTC), para o aviso da revisão.
ALTER TABLE empresa ADD COLUMN aliquotas_sn_alteradas_em TEXT;

-- Os produtos já gravados passam a 01 (revenda ou venda de mercadoria industrializada, Anexo I).
ALTER TABLE produto ADD COLUMN c_ativ_sn TEXT NOT NULL DEFAULT '01'
    CHECK (c_ativ_sn IN ('01', '02', '03', '04', '90'));
