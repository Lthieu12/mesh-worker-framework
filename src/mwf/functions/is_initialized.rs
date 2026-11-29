use super::super::MWF;
use super::super::MWF_DATA;
use crate::mwf::MWFPanic;

impl MWF {
    /// Checks whether MWF is currently initialized.
    ///
    /// # Arguments
    ///
    /// None.
    ///
    /// # Returns
    ///
    /// `true` if MWF is initialized; otherwise, `false`.
    pub fn is_initialized() -> bool {
        MWF_DATA.read().expect(MWFPanic::MWFData_ReadLockPoisoned.message()).is_some()
    }
}
