-- Dispensa do IBS/CBS no Simples Nacional (spec 0015): opção do emitente para emitir sem o grupo
-- enquanto a dispensa valer no app. Só uma coluna nova; os emitentes gravados ficam desligados.
ALTER TABLE empresa ADD COLUMN dispensa_ibs_cbs_sn INTEGER NOT NULL DEFAULT 0
    CHECK (dispensa_ibs_cbs_sn IN (0, 1));
