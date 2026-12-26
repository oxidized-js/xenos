use crate::Result;
use crate::server::XenosServer;

impl XenosServer {
    /// ## Examples
    /// ```
    #[doc = include_str!("../examples/open_api.rs")]
    /// ```

    pub async fn mount_open_api(
        &self,
        doc: utoipa::openapi::OpenApi,
        docs_path: &str,
        openapi_path: &str,
        write_file: Option<&str>,
    ) -> Result<()> {
        let json = doc
            .to_pretty_json()
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;

        if let Some(file_path) = write_file {
            let _ = std::fs::write(file_path, &json);
        }

        let html = utoipa_scalar::Scalar::new(doc).to_html();

        self.static_json(openapi_path, json)
            .await?;

        self.static_html(docs_path, html)
            .await
    }
}
