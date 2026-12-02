# Raízes ICP-Brasil embutidas no app

Certificados públicos das Autoridades Certificadoras Raiz Brasileiras, embutidos no binário só para
validar o certificado do **servidor** da SEFAZ, somados ao repositório do sistema
([ADR 0008](../../../docs/adr/0008-embedded-icp-brasil-roots.md)). Não validam o certificado A1 do
usuário nem as consultas à BrasilAPI e ao ViaCEP.

- **Origem:** repositório de certificados da AC Raiz no site do ITI (Instituto Nacional de Tecnologia
  da Informação, gov.br/iti), baixados pelo responsável pelo projeto.
- **Data do download:** 2026-12-02.
- **Formato:** PEM (um `CERTIFICATE` por arquivo, sem chave privada), extensão `.crt` como publicada.

| Arquivo | Titular (CN) | Validade | SHA-256 do arquivo | SHA-256 do certificado (DER) |
|---|---|---|---|---|
| `ICP-Brasilv5.crt` | Autoridade Certificadora Raiz Brasileira v5 | 2016-03-02 a 2029-03-02 | `5bd85f219695dabe6cf3d4bd713d9bd8e41b2323194022acf1acd658daef148a` | `CAA53FC6091C6951887C976E378F6EF89AA6377C55D97B6475422B71ED7E9B17` |
| `ICP-Brasilv10.crt` | Autoridade Certificadora Raiz Brasileira v10 | 2019-07-01 a 2032-07-01 | `3b3ef39649ba13e10a99bc042cfc112723d8e0503326174f15ab89941a0f33e0` | `6E0BFF069A26994C15DE2C4888CC54AF84882E5495B7FBF66BE9CCFFEC7489F6` |
| `ICP-Brasilv11.crt` | Autoridade Certificadora Raiz Brasileira v11 | 2019-07-01 a 2032-07-01 | `1437394beb7eb04180a94c480319f432dc27ca9d6ebc036b73f10e2a17a7d7d8` | `1406710058180FA4081AAB3F246F1702429C552A11FA3143B84C88CB3AB8E5E7` |

O SHA-256 do certificado é o que o ITI publica para conferência; o do arquivo é o que o teste
`emissor_nfe::raizes::testes::sha256_e_carga` recalcula. Para trocar ou acrescentar uma raiz: baixe do
ITI, confira o SHA-256 do certificado com o publicado, atualize esta tabela e a lista em
`src/raizes.rs`, e passe por PR (ADR 0008).
