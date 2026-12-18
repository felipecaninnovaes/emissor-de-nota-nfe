-- Informação adicional do produto (spec 0018, R1): o texto padrão que a linha da emissão começa
-- com e que vai no `infAdProd` do item. Só uma coluna nova; os produtos gravados ficam sem texto.
ALTER TABLE produto ADD COLUMN informacoes_adicionais TEXT;
