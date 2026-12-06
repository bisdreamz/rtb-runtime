use crate::BidResponse;
use crate::common::bidresponsestate::BidResponseState;
use actix_web::body::BoxBody;
#[cfg(feature = "simd-json")]
use actix_web::dev::Payload;
#[cfg(feature = "simd-json")]
use actix_web::web::{Bytes, BytesMut};
#[cfg(feature = "simd-json")]
use actix_web::{FromRequest, ResponseError};
use actix_web::{HttpRequest, HttpResponse, Responder};
#[cfg(feature = "simd-json")]
use futures_util::StreamExt;
#[cfg(feature = "simd-json")]
use futures_util::future::LocalBoxFuture;
use std::fmt;
use std::ops::Deref;

#[cfg(feature = "simd-json")]
const MAX_SIZE: usize = 262_144;

#[cfg(feature = "simd-json")]
use std::cell::RefCell;

#[cfg(feature = "simd-json")]
thread_local! {
    static JSON_BUFFERS: RefCell<simd_json::Buffers> = RefCell::default();
    static DECOMPRESSOR: RefCell<libdeflater::Decompressor> =
        RefCell::new(libdeflater::Decompressor::new());
}

#[cfg(feature = "simd-json")]
/// Extract the ISIZE field from a gzip trailer (last 4 bytes, little-endian)
/// Returns the uncompressed size modulo 2^32
pub(crate) fn extract_gzip_isize(compressed: &[u8]) -> Result<usize, FastJsonError> {
    if compressed.len() < 18 {
        // Minimum gzip file is 18 bytes (10 header + 8 trailer)
        return Err(FastJsonError::Decompression(
            "Invalid gzip: too small".to_string(),
        ));
    }

    // ISIZE is the last 4 bytes, little-endian
    let isize_bytes = &compressed[compressed.len() - 4..];
    let isize = u32::from_le_bytes([
        isize_bytes[0],
        isize_bytes[1],
        isize_bytes[2],
        isize_bytes[3],
    ]) as usize;

    // Clamp to MAX_SIZE to prevent zip bombs
    if isize > MAX_SIZE {
        return Err(FastJsonError::Overflow);
    }

    // If ISIZE is 0, it means the size is a multiple of 2^32 or unknown
    // Use a reasonable default
    if isize == 0 { Ok(MAX_SIZE) } else { Ok(isize) }
}

#[cfg(feature = "simd-json")]
pub(crate) fn decompress_gzip(compressed: &[u8]) -> Result<BytesMut, FastJsonError> {
    let isize = extract_gzip_isize(compressed)?;

    DECOMPRESSOR.with(|d| {
        let mut decompressor = d.borrow_mut();
        let mut decompressed = BytesMut::zeroed(isize);

        let actual_size = decompressor
            .gzip_decompress(compressed, &mut decompressed)
            .map_err(|e| FastJsonError::Decompression(format!("libdeflater error: {:?}", e)))?;

        decompressed.truncate(actual_size);
        Ok(decompressed)
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
/// Body metadata captured by [`FastJson`] without copying the request body.
pub struct BodyStats {
    /// Bytes received before optional gzip decompression.
    pub encoded_bytes: usize,
    /// Bytes passed to the JSON parser after optional decompression.
    pub decoded_bytes: usize,
    /// Whether gzip decompression was applied.
    pub gzip: bool,
}

pub struct FastJson<T> {
    value: T,
    body_stats: BodyStats,
}

impl<T> FastJson<T> {
    pub fn into_inner(self) -> T {
        self.value
    }

    /// Returns the parsed value and its request-body metadata.
    pub fn into_parts(self) -> (T, BodyStats) {
        (self.value, self.body_stats)
    }
}

impl<T> Deref for FastJson<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        &self.value
    }
}

#[derive(Debug)]
pub enum FastJsonError {
    Overflow,
    /// The parser error and the body that failed, after gzip decoding.
    #[cfg(feature = "simd-json")]
    Parse(simd_json::Error, Bytes),
    #[cfg(feature = "simd-json")]
    Payload(actix_web::error::PayloadError),
    #[cfg(not(feature = "simd-json"))]
    Payload(actix_web::Error),
    #[cfg(feature = "simd-json")]
    Decompression(String),
}

impl FastJsonError {
    /// The request body that failed to parse, after gzip decoding.
    pub fn body(&self) -> Option<&[u8]> {
        match self {
            #[cfg(feature = "simd-json")]
            FastJsonError::Parse(_, body) => Some(body),
            _ => None,
        }
    }
}

impl fmt::Display for FastJsonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FastJsonError::Overflow => write!(f, "Payload too large"),
            #[cfg(feature = "simd-json")]
            FastJsonError::Parse(e, _) => write!(f, "JSON parse error: {}", e),
            FastJsonError::Payload(e) => write!(f, "Payload error: {}", e),
            #[cfg(feature = "simd-json")]
            FastJsonError::Decompression(e) => write!(f, "Decompression error: {}", e),
        }
    }
}

impl std::error::Error for FastJsonError {}

#[cfg(feature = "simd-json")]
impl ResponseError for FastJsonError {
    fn error_response(&self) -> HttpResponse {
        match self {
            FastJsonError::Overflow => HttpResponse::PayloadTooLarge().finish(),
            FastJsonError::Parse(..) => HttpResponse::BadRequest().finish(),
            FastJsonError::Payload(_) => HttpResponse::BadRequest().finish(),
            FastJsonError::Decompression(_) => HttpResponse::BadRequest().finish(),
        }
    }
}

#[cfg(feature = "simd-json")]
impl<T> FromRequest for FastJson<T>
where
    T: serde::de::DeserializeOwned + 'static,
{
    type Error = FastJsonError;
    type Future = LocalBoxFuture<'static, Result<Self, Self::Error>>;

    fn from_request(req: &HttpRequest, payload: &mut Payload) -> Self::Future {
        let mut payload = payload.take();

        // Check if the request is gzip-compressed
        let is_gzip = req
            .headers()
            .get("content-encoding")
            .and_then(|v| v.to_str().ok())
            .map(|v| v.eq_ignore_ascii_case("gzip"))
            .unwrap_or(false);

        Box::pin(async move {
            let mut body = BytesMut::new();

            while let Some(chunk) = payload.next().await {
                let chunk = chunk.map_err(FastJsonError::Payload)?;

                if (body.len() + chunk.len()) > MAX_SIZE {
                    return Err(FastJsonError::Overflow);
                }

                body.extend_from_slice(&chunk);
            }

            let encoded_bytes = body.len();
            let body = body.freeze();

            // simd-json rewrites the buffer it parses, so it parses a copy and
            // the original stays intact for a parse error. A gzip body is
            // decoded into a new buffer anyway and decoded again on failure.
            let mut final_body = if is_gzip {
                decompress_gzip(&body)?
            } else {
                BytesMut::from(&body[..])
            };
            let decoded_bytes = final_body.len();

            let value = JSON_BUFFERS
                .with(|buffers| match buffers.try_borrow_mut() {
                    Ok(mut buffers) => {
                        simd_json::serde::from_slice_with_buffers(&mut final_body, &mut buffers)
                    }
                    Err(_) => simd_json::from_slice(&mut final_body),
                })
                .map_err(|error| {
                    let decoded = if is_gzip {
                        decompress_gzip(&body).map(BytesMut::freeze).unwrap_or(body)
                    } else {
                        body
                    };
                    FastJsonError::Parse(error, decoded)
                })?;
            Ok(FastJson {
                value,
                body_stats: BodyStats {
                    encoded_bytes,
                    decoded_bytes,
                    gzip: is_gzip,
                },
            })
        })
    }
}

pub struct JsonBidResponseState(pub BidResponseState);

impl Responder for JsonBidResponseState {
    type Body = BoxBody;

    fn respond_to(self, _req: &HttpRequest) -> HttpResponse<Self::Body> {
        match self.0 {
            BidResponseState::Bid(bidresponse) => HttpResponse::Ok().json(bidresponse),
            BidResponseState::NoBidReason { reqid, nbr, desc } => HttpResponse::Ok()
                .reason(desc.unwrap_or("No Bid"))
                .json(BidResponse {
                    id: reqid,
                    nbr: nbr as i32,
                    ..Default::default()
                }),
            BidResponseState::NoBid { desc } => {
                let response = HttpResponse::NoContent()
                    .reason(desc.unwrap_or("No Bid"))
                    .finish();
                response
            }
        }
    }
}

#[cfg(all(test, feature = "simd-json"))]
mod tests {
    use super::*;
    use actix_web::FromRequest;
    use actix_web::test::TestRequest;
    use std::io::Write;

    async fn extract_json(body: Vec<u8>, gzip: bool) -> FastJson<serde_json::Value> {
        let mut request = TestRequest::post();
        if gzip {
            request = request.insert_header(("content-encoding", "gzip"));
        }
        let (request, mut payload) = request.set_payload(body).to_http_parts();

        FastJson::from_request(&request, &mut payload)
            .await
            .unwrap()
    }

    #[test]
    fn test_extract_gzip_isize() {
        let data = b"Hello, World!";
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        encoder.write_all(data).unwrap();
        let compressed = encoder.finish().unwrap();

        let isize = extract_gzip_isize(&compressed).unwrap();
        assert_eq!(isize, data.len());
    }

    #[test]
    fn test_extract_gzip_isize_too_small() {
        let compressed = vec![0u8; 10];
        let result = extract_gzip_isize(&compressed);
        assert!(matches!(result, Err(FastJsonError::Decompression(_))));
    }

    #[test]
    fn test_extract_gzip_isize_overflow() {
        let mut fake_gzip = vec![0u8; 18];
        fake_gzip[0] = 0x1f;
        fake_gzip[1] = 0x8b;
        let large_size = (MAX_SIZE + 1) as u32;
        fake_gzip[14..18].copy_from_slice(&large_size.to_le_bytes());

        let result = extract_gzip_isize(&fake_gzip);
        assert!(matches!(result, Err(FastJsonError::Overflow)));
    }

    #[test]
    fn test_decompress_gzip() {
        let data = b"{\"test\": \"data\"}";
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        encoder.write_all(data).unwrap();
        let compressed = encoder.finish().unwrap();

        let compressed_buf = BytesMut::from(&compressed[..]);
        let decompressed = decompress_gzip(&compressed_buf).unwrap();

        assert_eq!(&decompressed[..], data);
    }

    #[test]
    fn test_decompress_gzip_with_json() {
        let json_data = br#"{"id":"123","imp":[{"id":"1","banner":{"w":300,"h":250}}]}"#;
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        encoder.write_all(json_data).unwrap();
        let compressed = encoder.finish().unwrap();

        let compressed_buf = BytesMut::from(&compressed[..]);
        let decompressed = decompress_gzip(&compressed_buf).unwrap();

        assert_eq!(&decompressed[..], json_data);
        assert!(serde_json::from_slice::<serde_json::Value>(&decompressed).is_ok());
    }

    #[actix_web::test]
    async fn fast_json_reports_plain_body_stats() {
        let body = br#"{"id":"request-1"}"#.to_vec();
        let body_len = body.len();
        let (value, stats) = extract_json(body, false).await.into_parts();

        assert_eq!(value["id"], "request-1");
        assert_eq!(stats.encoded_bytes, body_len);
        assert_eq!(stats.decoded_bytes, body_len);
        assert!(!stats.gzip);
    }

    #[actix_web::test]
    async fn fast_json_reports_gzip_body_stats() {
        let body = br#"{"id":"request-1","imp":[{"id":"1"}]}"#;
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        encoder.write_all(body).unwrap();
        let compressed = encoder.finish().unwrap();
        let compressed_len = compressed.len();

        let (value, stats) = extract_json(compressed, true).await.into_parts();

        assert_eq!(value["id"], "request-1");
        assert_eq!(stats.encoded_bytes, compressed_len);
        assert_eq!(stats.decoded_bytes, body.len());
        assert!(stats.gzip);
    }

    #[derive(serde::Deserialize)]
    struct Typed {
        #[allow(dead_code)]
        name: String,
        #[allow(dead_code)]
        n: u32,
    }

    async fn extract_error(body: Vec<u8>, gzip: bool) -> FastJsonError {
        let mut request = TestRequest::post();
        if gzip {
            request = request.insert_header(("content-encoding", "gzip"));
        }
        let (request, mut payload) = request.set_payload(body).to_http_parts();

        match FastJson::<Typed>::from_request(&request, &mut payload).await {
            Ok(_) => panic!("body should not parse"),
            Err(error) => error,
        }
    }

    // The escaped quote is rewritten in place by simd-json, so this proves the
    // error carries the original body, not the parser's buffer.
    const UNPARSEABLE: &[u8] = br#"{"name":"a\"b","n":"x"}"#;

    #[actix_web::test]
    async fn parse_error_carries_the_original_plain_body() {
        let error = extract_error(UNPARSEABLE.to_vec(), false).await;

        assert!(matches!(error, FastJsonError::Parse(..)));
        assert_eq!(error.body(), Some(UNPARSEABLE));
    }

    #[actix_web::test]
    async fn parse_error_carries_the_decoded_gzip_body() {
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        encoder.write_all(UNPARSEABLE).unwrap();

        let error = extract_error(encoder.finish().unwrap(), true).await;

        assert!(matches!(error, FastJsonError::Parse(..)));
        assert_eq!(error.body(), Some(UNPARSEABLE));
    }

    #[test]
    fn only_parse_errors_carry_a_body() {
        assert_eq!(FastJsonError::Overflow.body(), None);
    }
}
