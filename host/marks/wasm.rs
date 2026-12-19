#[no_mangle]
pub extern "C" fn emon_alloc(len: usize) -> *mut i32 {
    let words = len.div_ceil(4);
    Box::into_raw(vec![0i32; words].into_boxed_slice()) as *mut i32
}

#[no_mangle]
pub unsafe extern "C" fn emon_free(ptr: *mut i32, len: usize) {
    let slice = std::ptr::slice_from_raw_parts_mut(ptr, len.div_ceil(4));
    drop(unsafe { Box::from_raw(slice) });
}
