# Changelog

Todas as mudanças relevantes para usuários deste projeto. Formato baseado em [Keep a Changelog](https://keepachangelog.com/pt-BR/1.1.0/); versionamento [SemVer](https://semver.org/lang/pt-BR/).

## [Unreleased]

### Added
- CLI `nfe-poc` (prova de conceito, só homologação da SEFAZ-SP): `status`, `emitir`, `consultar`, `cancelar`, `inutilizar` e `danfe`.
- NF-e modelo 55 no leiaute 4.00 com o grupo IBS/CBS, assinada (XMLDSIG) e validada no XSD oficial (`xmllint`) antes do envio.
- Reconciliação pela chave de acesso em caso de envio incerto ou duplicidade; a CLI nunca reenvia sozinha.
- DANFE simples em PDF com código de barras CODE-128 da chave (subconjunto C; com CNPJ alfanumérico, C nos dígitos e B nas letras).
- Código de saída 2 quando a SEFAZ recusa, denega ou deixa a situação incerta.
- Opção `xsd` no `nfe-poc.toml`; caminhos relativos da configuração valem a partir da pasta do arquivo.
- Tratamento de NF-e denegada (110, 301–303): `procNFe` gravado, número consumido, sem DANFE.
- App desktop `emissor-nfe` (só homologação da SEFAZ-SP, ainda sem emissão): senha mestra com o banco inteiro cifrado (SQLCipher), botão "Bloquear" e uma instância por vez.
- Cadastro de emitentes no app: CNPJ numérico ou alfanumérico, IE de SP, CRT, endereço com código IBGE, consulta de CNPJ (BrasilAPI) e de CEP (ViaCEP); emitente é desativado e reativado, nunca apagado.
- Certificado A1 por emitente no app, guardado cifrado, com histórico, um ativo por vez e aviso quando vence em 30 dias ou menos.
- "Status da SEFAZ" no app, com o certificado ativo do emitente.

<!-- Seções possíveis: Added, Changed, Deprecated, Removed, Fixed, Security -->
