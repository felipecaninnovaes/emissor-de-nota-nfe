-- Vários itens por nota (spec 0004, R6). O formulário da emissão guardado em `nota.formulario`
-- deixa de ter um item solto (`produtoId`, `quantidade`, `precoUnitario`) e passa a ter a lista
-- `itens`, com os mesmos campos em cada linha. As notas já gravadas viram uma lista de 1 linha.
--
-- A migração roda numa transação: formulário fora do formato esperado quebra o CHECK abaixo, nada
-- é reescrito e o cofre não abre, em vez de deixar uma rejeitada que não se consegue reenviar.

CREATE TEMP TABLE conferencia_formulario (ok INTEGER NOT NULL CHECK (ok = 1));

INSERT INTO conferencia_formulario (ok)
SELECT json_valid(formulario)
       AND json_type(formulario, '$.produtoId') = 'integer'
       AND json_type(formulario, '$.quantidade') = 'text'
       AND json_type(formulario, '$.precoUnitario') = 'text'
       AND json_type(formulario, '$.itens') IS NULL
FROM nota;

DROP TABLE conferencia_formulario;

UPDATE nota
SET formulario = json_set(
    json_remove(formulario, '$.produtoId', '$.quantidade', '$.precoUnitario'),
    '$.itens',
    json_array(json_object(
        'produtoId', json_extract(formulario, '$.produtoId'),
        'quantidade', json_extract(formulario, '$.quantidade'),
        'precoUnitario', json_extract(formulario, '$.precoUnitario')
    ))
);
