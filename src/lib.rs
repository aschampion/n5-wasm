use js_sys;
use n5;
use serde_json;
use wasm_bindgen;
use wasm_bindgen_futures;
use web_sys;

mod utils;

use std::future::Future;
use std::io::{
    Error,
    ErrorKind,
};

use js_sys::Promise;
use serde::Serialize;
use wasm_bindgen::prelude::*;

use n5::prelude::*;
use n5::{data_type_match, data_type_rstype_replace};


pub mod http_fetch;


pub trait N5PromiseReader {
    /// Get the N5 specification version of the container.
    fn get_version(&self) -> Promise;

    fn get_dataset_attributes(&self, path_name: &str) -> Promise;

    fn exists(&self, path_name: &str) -> Promise;

    fn dataset_exists(&self, path_name: &str) -> Promise;

    fn read_block(
        &self,
        path_name: &str,
        data_attrs: &wrapped::DatasetAttributes,
        grid_position: Vec<u64>,
    ) -> Promise;

    fn list_attributes(&self, path_name: &str) -> Promise;
}

/// The returned promises use a copy of the reader, so they don't reference
/// the reader itself.
impl<T> N5PromiseReader for T where T: N5AsyncReader + Clone + 'static {
    fn get_version(&self) -> Promise {
        let reader = self.clone();
        future_to_promise(async move {
            let version = N5AsyncReader::get_version(&reader).await?;
            Ok(JsValue::from(wrapped::Version(version)))
        })
    }

    fn get_dataset_attributes(&self, path_name: &str) -> Promise {
        let reader = self.clone();
        let path_name = path_name.to_owned();
        future_to_promise(async move {
            let data_attrs = N5AsyncReader::get_dataset_attributes(&reader, &path_name).await?;
            Ok(JsValue::from(wrapped::DatasetAttributes(data_attrs)))
        })
    }

    fn exists(&self, path_name: &str) -> Promise {
        let reader = self.clone();
        let path_name = path_name.to_owned();
        future_to_promise(async move {
            Ok(JsValue::from(N5AsyncReader::exists(&reader, &path_name).await?))
        })
    }

    fn dataset_exists(&self, path_name: &str) -> Promise {
        let reader = self.clone();
        let path_name = path_name.to_owned();
        future_to_promise(async move {
            Ok(JsValue::from(N5AsyncReader::dataset_exists(&reader, &path_name).await?))
        })
    }

    fn read_block(
        &self,
        path_name: &str,
        data_attrs: &wrapped::DatasetAttributes,
        grid_position: Vec<u64>,
    ) -> Promise {
        let reader = self.clone();
        let path_name = path_name.to_owned();
        let data_attrs = data_attrs.0.clone();

        data_type_match! {
            data_attrs.get_data_type(),
            future_to_promise(async move {
                let maybe_block = N5AsyncReader::read_block::<RsType>(
                    &reader, &path_name, &data_attrs, grid_position.into()).await?;
                Ok(JsValue::from(
                    maybe_block.map(<RsType as VecBlockMonomorphizerReflection>::MONOMORPH::from)))
            })
        }
    }

    fn list_attributes(
        &self,
        path_name: &str,
    ) -> Promise {
        let reader = self.clone();
        let path_name = path_name.to_owned();
        future_to_promise(async move {
            // TODO: Superfluous conversion from JSON to JsValue to serde to JsValue.
            let attributes = N5AsyncReader::list_attributes(&reader, &path_name).await?;
            to_js(&attributes)
        })
    }
}


pub trait N5PromiseEtagReader {
    fn block_etag(
        &self,
        path_name: &str,
        data_attrs: &wrapped::DatasetAttributes,
        grid_position: Vec<u64>,
    ) -> Promise;

    fn read_block_with_etag(
        &self,
        path_name: &str,
        data_attrs: &wrapped::DatasetAttributes,
        grid_position: Vec<u64>,
    ) -> Promise;
}

/// The returned promises use a copy of the reader, so they don't reference
/// the reader itself.
impl<T> N5PromiseEtagReader for T where T: N5AsyncEtagReader + Clone + 'static {
    fn block_etag(
        &self,
        path_name: &str,
        data_attrs: &wrapped::DatasetAttributes,
        grid_position: Vec<u64>,
    ) -> Promise {
        let reader = self.clone();
        let path_name = path_name.to_owned();
        let data_attrs = data_attrs.0.clone();
        future_to_promise(async move {
            let etag = N5AsyncEtagReader::block_etag(
                &reader, &path_name, &data_attrs, grid_position.into()).await?;
            Ok(JsValue::from(etag))
        })
    }

    fn read_block_with_etag(
        &self,
        path_name: &str,
        data_attrs: &wrapped::DatasetAttributes,
        grid_position: Vec<u64>,
    ) -> Promise {
        let reader = self.clone();
        let path_name = path_name.to_owned();
        let data_attrs = data_attrs.0.clone();

        data_type_match! {
            data_attrs.get_data_type(),
            future_to_promise(async move {
                let maybe_block = N5AsyncEtagReader::read_block_with_etag::<RsType>(
                    &reader, &path_name, &data_attrs, grid_position.into()).await?;
                Ok(JsValue::from(
                    maybe_block.map(<RsType as VecBlockMonomorphizerReflection>::MONOMORPH::from)))
            })
        }
    }
}


/// This trait exists to preserve type information between calls (rather than
/// erasing it with `Promise`) and for easier potential future compatibility
/// with an N5 core async trait.
#[allow(async_fn_in_trait)]
pub trait N5AsyncReader {
    async fn get_version(&self) -> Result<n5::Version, Error>;

    async fn get_dataset_attributes(&self, path_name: &str) ->
        Result<n5::DatasetAttributes, Error>;

    async fn exists(&self, path_name: &str) -> Result<bool, Error>;

    async fn dataset_exists(&self, path_name: &str) -> Result<bool, Error> {
        let (exists, has_attr) = futures::join!(
            self.exists(path_name),
            self.get_dataset_attributes(path_name));
        Ok(exists? && has_attr.is_ok())
    }

    async fn read_block<T>(
        &self,
        path_name: &str,
        data_attrs: &DatasetAttributes,
        grid_position: GridCoord,
    ) -> Result<Option<VecDataBlock<T>>, Error>
            where VecDataBlock<T>: DataBlock<T> + n5::ReadableDataBlock,
                T: ReflectedType;

    async fn list(&self, path_name: &str) -> Result<Vec<String>, Error>;

    async fn list_attributes(&self, path_name: &str) -> Result<serde_json::Value, Error>;
}


#[allow(async_fn_in_trait)]
pub trait N5AsyncEtagReader {
    async fn block_etag(
        &self,
        path_name: &str,
        data_attrs: &DatasetAttributes,
        grid_position: GridCoord,
    ) -> Result<Option<String>, Error>;

    async fn read_block_with_etag<T>(
        &self,
        path_name: &str,
        data_attrs: &DatasetAttributes,
        grid_position: GridCoord,
    ) -> Result<Option<(VecDataBlock<T>, Option<String>)>, Error>
            where VecDataBlock<T>: DataBlock<T> + n5::ReadableDataBlock,
                T: ReflectedType;
}


/// Convert a future into a JS promise, which is rejected with a JS error if
/// the future fails.
fn future_to_promise<F>(future: F) -> Promise
        where F: Future<Output = Result<JsValue, Error>> + 'static {
    wasm_bindgen_futures::future_to_promise(async move {
        future.await.map_err(|error| {
            let js_error = js_sys::Error::new(&format!("{:?}", error));
            JsValue::from(js_error)
        })
    })
}

fn convert_jsvalue_error(error: JsValue) -> Error {
    Error::new(std::io::ErrorKind::Other, format!("{:?}", error))
}

/// Convert a value into plain JS values (objects rather than maps), like
/// `JSON.parse()` would create them.
fn to_js<T: Serialize + ?Sized>(value: &T) -> Result<JsValue, Error> {
    value.serialize(&serde_wasm_bindgen::Serializer::json_compatible())
        .map_err(|error| Error::new(ErrorKind::InvalidData, error.to_string()))
}

fn from_js<T: serde::de::DeserializeOwned>(value: JsValue) -> Result<T, Error> {
    serde_wasm_bindgen::from_value(value)
        .map_err(|error| Error::new(ErrorKind::InvalidData, error.to_string()))
}


pub mod wrapped {
    use super::*;

    #[wasm_bindgen]
    pub struct Version(pub(crate) n5::Version);

    #[wasm_bindgen]
    impl Version {
        pub fn to_string(&self) -> String {
            self.0.to_string()
        }
    }

    #[wasm_bindgen]
    #[derive(serde::Deserialize, serde::Serialize)]
    pub struct DatasetAttributes(pub(crate) n5::DatasetAttributes);

    #[wasm_bindgen]
    impl DatasetAttributes {
        pub fn get_dimensions(&self) -> Vec<u64> {
            self.0.get_dimensions().to_owned()
        }

        pub fn get_block_size(&self) -> Vec<u32> {
            self.0.get_block_size().to_owned()
        }

        pub fn get_data_type(&self) -> String {
            self.0.get_data_type().to_string()
        }

        pub fn get_compression(&self) -> String {
            self.0.get_compression().to_string()
        }

        pub fn get_ndim(&self) -> usize {
            self.0.get_ndim()
        }

        /// Get the total number of elements possible given the dimensions.
        pub fn get_num_elements(&self) -> usize {
            self.0.get_num_elements()
        }

        /// Get the total number of elements possible in a block.
        pub fn get_block_num_elements(&self) -> usize {
            self.0.get_block_num_elements()
        }

        pub fn to_json(&self) -> JsValue {
            to_js(self).unwrap()
        }

        pub fn from_json(js: &JsValue) -> Self {
            from_js(js.clone()).unwrap()
        }
    }
}

trait VecBlockMonomorphizerReflection {
    type MONOMORPH;
}

macro_rules! data_block_monomorphizer {
    ($d_name:ident, $d_type:ty) => {
        #[wasm_bindgen]
        pub struct $d_name(VecDataBlock<$d_type>, Option<String>);

        impl VecBlockMonomorphizerReflection for $d_type {
            type MONOMORPH = $d_name;
        }

        impl From<VecDataBlock<$d_type>> for $d_name {
            fn from(block: VecDataBlock<$d_type>) -> Self {
                $d_name(block, None)
            }
        }

        impl From<(VecDataBlock<$d_type>, Option<String>)> for $d_name {
            fn from((block, etag): (VecDataBlock<$d_type>, Option<String>)) -> Self {
                $d_name(block, etag)
            }
        }

        #[wasm_bindgen]
        impl $d_name {
            pub fn get_size(&self) -> Vec<u32> {
                self.0.get_size().to_owned()
            }

            pub fn get_grid_position(&self) -> Vec<u64> {
                self.0.get_grid_position().to_owned()
            }

            pub fn get_data(&self) -> Vec<$d_type> {
                self.0.get_data().to_owned()
            }

            pub fn into_data(self) -> Vec<$d_type> {
                self.0.into_data()
            }

            pub fn get_num_elements(&self) -> u32 {
                self.0.get_num_elements()
            }

            pub fn get_etag(&self) -> Option<String> {
                self.1.to_owned()
            }
        }
    }
}

data_block_monomorphizer!(VecDataBlockUINT8,  u8);
data_block_monomorphizer!(VecDataBlockUINT16, u16);
data_block_monomorphizer!(VecDataBlockUINT32, u32);
data_block_monomorphizer!(VecDataBlockUINT64, u64);
data_block_monomorphizer!(VecDataBlockINT8,  i8);
data_block_monomorphizer!(VecDataBlockINT16, i16);
data_block_monomorphizer!(VecDataBlockINT32, i32);
data_block_monomorphizer!(VecDataBlockINT64, i64);
data_block_monomorphizer!(VecDataBlockFLOAT32, f32);
data_block_monomorphizer!(VecDataBlockFLOAT64, f64);
