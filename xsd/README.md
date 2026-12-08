# Schemas XML oficiais da NF-e

Arquivos copiados **sem alteração** do [Portal da NF-e](https://www.nfe.fazenda.gov.br/portal/listaConteudo.aspx?tipoConteudo=BMPFMBoln3w=) (Documentos › Esquemas XML), baixados em 2026-12-01. Ficam fora dos hooks de formatação (`.pre-commit-config.yaml`) e do ajuste de fim de linha (`.gitattributes`). Usados pela `nfe-poc` para validar com `xmllint` todo XML antes do envio (spec 0001, R7).

## Pacotes de origem

| Pacote (ZIP) | Publicado | SHA-256 do ZIP |
|---|---|---|
| `PL_010h_v1.03.zip` — NT 2026.006 v1.00, NT 2026.008 v1.01, NT 2026.005 v1.00 (inclui RTC / IBS-CBS) | 13/11/2026 | `bcbf6b277f79a6983d69016dfe0430f09b8a191997a4706a24938acddc18dc81` |
| `PL_010d_v1.03.zip` — CNPJ alfanumérico, NT 2026.004 v1.01 | 10/07/2026 | `45ceefe4dfbbfec93958283b650a2f1e1734784f4770d070b9907754de081d9b` |
| `PL_009_V4_00_NT_2020_006_v1.20.zip` — último pacote completo com os schemas raiz dos serviços | 17/03/2021 | `be222eb8336bfb38faf39af769c3bf221d537a6a844f66fb46bc3281fe56dfd8` |
| `Evento_Canc_PL_v1.01_NT_2018_004.zip` — evento de cancelamento 110111 | 21/12/2018 | `71ccd5fcc48f9604a2a8965146df45e3b73e96e87942ab3391be0d55cc0df718` |
| `Evento_CCe_PL_v1.01.zip` — evento carta de correção 110110 (baixado em 2026-12-08) | 30/05/2014 | `c300695ae3344dcb0c000ec806559e7392c54f7be99599274965050112771f77` |

Os pacotes 010x publicam só os arquivos que mudaram. Por isso `nfe-v4.00/` junta, para cada arquivo, a versão mais nova:

| Pasta / arquivos | Origem |
|---|---|
| `nfe-v4.00/` `leiauteNFe`, `nfe`, `tiposBasico_v4.00`, `DFeTiposBasicos`, `xmldsig-core-schema` | PL_010h |
| `nfe-v4.00/` `consSitNFe`, `leiauteConsSitNFe`, `leiauteInutNFe`, `procInutNFe`, `retConsReciNFe`, `retConsSitNFe` | PL_010d |
| `nfe-v4.00/` `consReciNFe`, `consStatServ`, `enviNFe`, `inutNFe`, `leiauteConsStatServ`, `procNFe`, `retConsStatServ`, `retEnviNFe`, `retInutNFe` | PL_009 (sem versão mais nova publicada) |
| `evento-cancelamento-v1.00/` (todos) | Evento_Canc_PL_v1.01 |
| `evento-cce-v1.00/` (todos) | Evento_CCe_PL_v1.01 |

## Limitações conhecidas
- Os schemas do cancelamento (2018) e da carta de correção (2014) usam o `TCnpj` numérico do `tiposBasico_v1.03.xsd` de cada pacote (os dois arquivos têm o mesmo nome e conteúdos diferentes, por isso cada pacote fica na sua pasta); um emitente com CNPJ alfanumérico não valida nele. Na Fase 0 o emitente de teste tem CNPJ numérico.
- Ao publicar um pacote novo, troque só os arquivos que ele traz e atualize as tabelas acima.
