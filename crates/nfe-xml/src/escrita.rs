//! Escritor de XML dos documentos que o emissor gera (NF-e, pedidos, evento, inutilização): um só
//! escape para texto e atributos. A canonicalização (`c14n.rs`) tem os escapes próprios da
//! especificação, que são outros.
//!
//! Copiado do Emissor de NFS-e (ADR 0004). O escape é o mesmo; a raiz deixou de ser fixa
//! (`Xml::raiz` com o namespace da NFS-e) e passou a ser escrita com [`Xml::abrir_com`], porque os
//! leiautes da NF-e põem `versao` em lugares diferentes (`infNFe`, `evento`, `inutNFe`, `enviNFe`).

/// Escritor mínimo de XML. Os leiautes só usam atributos `xmlns`, `versao` e `Id`.
pub(crate) struct Xml(pub(crate) String);

impl Xml {
    /// Documento vazio com a declaração XML.
    pub(crate) fn com_declaracao(capacidade: usize) -> Self {
        let mut x = Xml(String::with_capacity(capacidade));
        x.0.push_str(r#"<?xml version="1.0" encoding="UTF-8"?>"#);
        x
    }

    /// Fragmento sem declaração (só nos testes do escritor).
    #[cfg(test)]
    pub(crate) fn fragmento(capacidade: usize) -> Self {
        Xml(String::with_capacity(capacidade))
    }

    pub(crate) fn abrir(&mut self, tag: &str) {
        self.0.push('<');
        self.0.push_str(tag);
        self.0.push('>');
    }

    /// Tag de abertura com atributos, na ordem dada; os valores passam pelo mesmo escape do texto.
    pub(crate) fn abrir_com(&mut self, tag: &str, atributos: &[(&str, &str)]) {
        self.0.push('<');
        self.0.push_str(tag);
        for (nome, valor) in atributos {
            self.0.push(' ');
            self.0.push_str(nome);
            self.0.push_str("=\"");
            escapar(valor, &mut self.0);
            self.0.push('"');
        }
        self.0.push('>');
    }

    pub(crate) fn fechar(&mut self, tag: &str) {
        self.0.push_str("</");
        self.0.push_str(tag);
        self.0.push('>');
    }

    pub(crate) fn campo(&mut self, tag: &str, valor: impl AsRef<str>) {
        self.abrir(tag);
        escapar(valor.as_ref(), &mut self.0);
        self.fechar(tag);
    }

    pub(crate) fn opcional<T: AsRef<str>>(&mut self, tag: &str, valor: Option<T>) {
        if let Some(v) = valor {
            self.campo(tag, v);
        }
    }

    /// Insere, sem a declaração XML, um fragmento gerado por este crate (ex.: a `NFe` assinada dentro
    /// do `enviNFe`) ou recortado de um retorno já analisado pelo `roxmltree` (`protNFe` no `nfeProc`).
    /// Nunca recebe texto que não tenha passado por um desses dois caminhos.
    pub(crate) fn embutir(&mut self, xml_gerado: &str) {
        let sem_declaracao = match xml_gerado.strip_prefix("<?xml") {
            Some(resto) => resto.split_once("?>").map_or(xml_gerado, |(_, depois)| depois),
            None => xml_gerado,
        };
        self.0.push_str(sem_declaracao);
    }
}

fn escapar(texto: &str, saida: &mut String) {
    for c in texto.chars() {
        match c {
            '&' => saida.push_str("&amp;"),
            '<' => saida.push_str("&lt;"),
            '>' => saida.push_str("&gt;"),
            '"' => saida.push_str("&quot;"),
            // \r viraria \n no parser; preservar como referência.
            '\r' => saida.push_str("&#xD;"),
            _ => saida.push(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapa_texto_e_atributos() {
        let mut x = Xml::fragmento(64);
        x.abrir_com("a", &[("Id", "x\"<&")]);
        x.campo("b", "1 < 2 & \"3\"\r");
        x.opcional::<&str>("c", None);
        x.fechar("a");
        assert_eq!(
            x.0,
            r#"<a Id="x&quot;&lt;&amp;"><b>1 &lt; 2 &amp; &quot;3&quot;&#xD;</b></a>"#
        );
    }

    #[test]
    fn embutir_descarta_a_declaracao() {
        let mut x = Xml::com_declaracao(64);
        x.abrir("lote");
        x.embutir(r#"<?xml version="1.0" encoding="UTF-8"?><NFe/>"#);
        x.fechar("lote");
        assert_eq!(x.0, r#"<?xml version="1.0" encoding="UTF-8"?><lote><NFe/></lote>"#);
    }
}
