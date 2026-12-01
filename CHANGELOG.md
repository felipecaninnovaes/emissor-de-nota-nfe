# Changelog

Todas as mudanças relevantes para usuários deste projeto. Formato baseado em [Keep a Changelog](https://keepachangelog.com/pt-BR/1.1.0/); versionamento [SemVer](https://semver.org/lang/pt-BR/).

## [Unreleased]

### Added
- CLI `nfe-poc` (prova de conceito, só homologação da SEFAZ-SP): `status`, `emitir`, `consultar`, `cancelar`, `inutilizar` e `danfe`.
- NF-e modelo 55 no leiaute 4.00 com o grupo IBS/CBS, assinada (XMLDSIG) e validada no XSD oficial (`xmllint`) antes do envio.
- Reconciliação pela chave de acesso em caso de envio incerto ou duplicidade; a CLI nunca reenvia sozinha.
- DANFE simples em PDF com código de barras CODE-128 da chave (subconjunto C; B quando o CNPJ é alfanumérico).
- Tratamento de NF-e denegada (110, 301–303): `procNFe` gravado, número consumido, sem DANFE.

<!-- Seções possíveis: Added, Changed, Deprecated, Removed, Fixed, Security -->
