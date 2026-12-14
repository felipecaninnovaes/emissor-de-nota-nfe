-- Destinatário de qualquer UF (spec 0013, R10): a venda interestadual tira o CHECK (uf = 'SP').
--
-- O CHECK é da própria coluna, então DROP COLUMN é permitido (como na 0010 com `empresa.ambiente`);
-- `destinatario` não é recriada e as notas que apontam para ela não são tocadas. Até aqui todo
-- destinatário era de SP (o CHECK antigo garantia): o padrão 'SP' devolve a UF de cada um.
ALTER TABLE destinatario DROP COLUMN uf;
ALTER TABLE destinatario ADD COLUMN uf TEXT NOT NULL DEFAULT 'SP'
    CHECK (uf IN ('AC', 'AL', 'AP', 'AM', 'BA', 'CE', 'DF', 'ES', 'GO', 'MA', 'MT', 'MS', 'MG', 'PA',
                  'PB', 'PR', 'PE', 'PI', 'RJ', 'RN', 'RS', 'RO', 'RR', 'SC', 'SP', 'SE', 'TO'));
