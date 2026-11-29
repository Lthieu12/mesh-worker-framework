use super::super::MWF;
use super::super::MWF_DATA;
use super::super::MWFConfig;
use crate::mwf::MWFError;
use crate::mwf::MWFPanic;

impl MWF {
    /// Returns a copy of the configuration used to initialize MWF.
    ///
    /// # Arguments
    ///
    /// None.
    ///
    /// # Returns
    ///
    /// A copy of the [`MWFConfig`] used to initialize MWF, or `MWFError::Framework_NotInitialized`
    /// if MWF is not initialized.
    pub fn get_config() -> Result<MWFConfig, MWFError> {
        let mwf_data_guard = MWF_DATA.read().expect(MWFPanic::MWFData_ReadLockPoisoned.message());

        let mwf_data = mwf_data_guard.as_ref().ok_or(MWFError::Framework_NotInitialized)?;

        Ok(mwf_data.configuration.clone())
    }
}
