use xenos::Error;

#[derive(Debug, Error)]
pub enum XenosError {
	InvalidRoute {
		#[error("Invalid route pattern `{pattern}`: {source}")]
		pattern: String,
		source: matchit::InsertError,
	},
	#[error(transparent)]
	Io(#[from] std::io::Error),
}
