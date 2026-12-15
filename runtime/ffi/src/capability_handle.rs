//! Typed handles for capability descriptors.
//!
//! Each capability kind has a wrapper type that `CapabilityHandle` can register
//! and validate through a common interface.

use crate::CapabilityDescriptor;

/// Type information for the GC capability.
#[derive(Debug, Clone)]
pub struct GcCapability {
    /// Public metadata for the GC capability.
    descriptor: CapabilityDescriptor,
}

impl GcCapability {
    /// Creates a GC capability from a descriptor.
    ///
    /// # Notes
    ///
    /// The result takes ownership of `descriptor`.
    pub fn new(descriptor: CapabilityDescriptor) -> Self {
        Self { descriptor }
    }

    /// Borrows the descriptor.
    pub fn descriptor(&self) -> &CapabilityDescriptor {
        &self.descriptor
    }

    /// Mutably borrows the descriptor.
    pub fn descriptor_mut(&mut self) -> &mut CapabilityDescriptor {
        &mut self.descriptor
    }

    /// Placeholder for a future GC API extension.
    pub fn collect(&self) {
        // stub: Call the equivalent of `gc.collect` and record it in the audit log.
    }
}

/// Placeholder for the I/O capability.
#[derive(Debug, Clone)]
pub struct IoCapability {
    /// Public metadata for the I/O capability.
    descriptor: CapabilityDescriptor,
    /// I/O metadata stored by the prelude-only facade.
    metadata: IoCapabilityMetadata,
}

/// I/O metadata for the prelude-only facade.
#[derive(Debug, Clone, Default)]
pub struct IoCapabilityMetadata;

impl IoCapability {
    /// Creates an I/O capability from a descriptor.
    ///
    /// # Notes
    ///
    /// The result takes ownership of `descriptor`.
    pub fn new(descriptor: CapabilityDescriptor, metadata: IoCapabilityMetadata) -> Self {
        Self {
            descriptor,
            metadata,
        }
    }

    /// Borrows the descriptor.
    pub fn descriptor(&self) -> &CapabilityDescriptor {
        &self.descriptor
    }

    /// Mutably borrows the descriptor.
    pub fn descriptor_mut(&mut self) -> &mut CapabilityDescriptor {
        &mut self.descriptor
    }

    /// Borrows the I/O metadata.
    pub fn metadata(&self) -> &IoCapabilityMetadata {
        &self.metadata
    }
}

/// Asynchronous runtime capability.
#[derive(Debug, Clone)]
pub struct AsyncRuntimeCapability {
    /// Public metadata for the asynchronous runtime capability.
    descriptor: CapabilityDescriptor,
}

impl AsyncRuntimeCapability {
    /// Creates an asynchronous runtime capability from a descriptor.
    ///
    /// # Notes
    ///
    /// The result takes ownership of `descriptor`.
    pub fn new(descriptor: CapabilityDescriptor) -> Self {
        Self { descriptor }
    }

    /// Borrows the descriptor.
    pub fn descriptor(&self) -> &CapabilityDescriptor {
        &self.descriptor
    }

    /// Mutably borrows the descriptor.
    pub fn descriptor_mut(&mut self) -> &mut CapabilityDescriptor {
        &mut self.descriptor
    }
}

/// Audit capability.
#[derive(Debug, Clone)]
pub struct AuditCapability {
    /// Public metadata for the audit capability.
    descriptor: CapabilityDescriptor,
}

impl AuditCapability {
    /// Creates an audit capability from a descriptor.
    ///
    /// # Notes
    ///
    /// The result takes ownership of `descriptor`.
    pub fn new(descriptor: CapabilityDescriptor) -> Self {
        Self { descriptor }
    }

    /// Borrows the descriptor.
    pub fn descriptor(&self) -> &CapabilityDescriptor {
        &self.descriptor
    }

    /// Mutably borrows the descriptor.
    pub fn descriptor_mut(&mut self) -> &mut CapabilityDescriptor {
        &mut self.descriptor
    }
}

/// Metrics capability.
#[derive(Debug, Clone)]
pub struct MetricsCapability {
    /// Public metadata for the metrics capability.
    descriptor: CapabilityDescriptor,
}

impl MetricsCapability {
    /// Creates a metrics capability from a descriptor.
    ///
    /// # Notes
    ///
    /// The result takes ownership of `descriptor`.
    pub fn new(descriptor: CapabilityDescriptor) -> Self {
        Self { descriptor }
    }

    /// Borrows the descriptor.
    pub fn descriptor(&self) -> &CapabilityDescriptor {
        &self.descriptor
    }

    /// Mutably borrows the descriptor.
    pub fn descriptor_mut(&mut self) -> &mut CapabilityDescriptor {
        &mut self.descriptor
    }
}

/// Plugin capability.
#[derive(Debug, Clone)]
pub struct PluginCapability {
    /// Public metadata for the plugin capability.
    descriptor: CapabilityDescriptor,
}

impl PluginCapability {
    /// Creates a plugin capability from a descriptor.
    ///
    /// # Notes
    ///
    /// The result takes ownership of `descriptor`.
    pub fn new(descriptor: CapabilityDescriptor) -> Self {
        Self { descriptor }
    }

    /// Borrows the descriptor.
    pub fn descriptor(&self) -> &CapabilityDescriptor {
        &self.descriptor
    }

    /// Mutably borrows the descriptor.
    pub fn descriptor_mut(&mut self) -> &mut CapabilityDescriptor {
        &mut self.descriptor
    }
}

/// Security capability that guarantees the audit and policy ABI.
#[derive(Debug, Clone)]
pub struct SecurityCapability {
    /// Public metadata for the security capability.
    pub descriptor: CapabilityDescriptor,
}

impl SecurityCapability {
    /// Creates a security capability from a descriptor.
    ///
    /// # Notes
    ///
    /// The result takes ownership of `descriptor`.
    pub fn new(descriptor: CapabilityDescriptor) -> Self {
        Self { descriptor }
    }

    /// Borrows the descriptor.
    pub fn descriptor(&self) -> &CapabilityDescriptor {
        &self.descriptor
    }

    /// Mutably borrows the descriptor.
    pub fn descriptor_mut(&mut self) -> &mut CapabilityDescriptor {
        &mut self.descriptor
    }
}

/// Capability for mutable references.
#[derive(Debug, Clone)]
pub struct RefCapability {
    /// Public metadata for the reference capability.
    descriptor: CapabilityDescriptor,
}

impl RefCapability {
    /// Creates a reference capability from a descriptor.
    ///
    /// # Notes
    ///
    /// The result takes ownership of `descriptor`.
    pub fn new(descriptor: CapabilityDescriptor) -> Self {
        Self { descriptor }
    }

    /// Borrows the descriptor.
    pub fn descriptor(&self) -> &CapabilityDescriptor {
        &self.descriptor
    }

    /// Mutably borrows the descriptor.
    pub fn descriptor_mut(&mut self) -> &mut CapabilityDescriptor {
        &mut self.descriptor
    }
}

/// Typed capability handle.
#[derive(Debug, Clone)]
pub enum CapabilityHandle {
    /// GC capability handle.
    Gc(GcCapability),
    /// I/O capability handle.
    Io(IoCapability),
    /// Asynchronous runtime capability handle.
    Async(AsyncRuntimeCapability),
    /// Audit capability handle.
    Audit(AuditCapability),
    /// Metrics capability handle.
    Metrics(MetricsCapability),
    /// Plugin capability handle.
    Plugin(PluginCapability),
    /// Security capability handle.
    Security(SecurityCapability),
    /// Reference capability handle.
    Ref(RefCapability),
}

impl CapabilityHandle {
    /// Creates a GC capability handle.
    ///
    /// The result takes ownership of `descriptor`.
    pub fn gc(descriptor: CapabilityDescriptor) -> Self {
        CapabilityHandle::Gc(GcCapability::new(descriptor))
    }

    /// Creates an I/O capability handle.
    ///
    /// The result takes ownership of `descriptor`.
    pub fn io(descriptor: CapabilityDescriptor) -> Self {
        CapabilityHandle::Io(IoCapability::new(descriptor, IoCapabilityMetadata))
    }

    /// Creates an asynchronous runtime capability handle.
    ///
    /// The result takes ownership of `descriptor`.
    pub fn async_runtime(descriptor: CapabilityDescriptor) -> Self {
        CapabilityHandle::Async(AsyncRuntimeCapability::new(descriptor))
    }

    /// Creates an audit capability handle.
    ///
    /// The result takes ownership of `descriptor`.
    pub fn audit(descriptor: CapabilityDescriptor) -> Self {
        CapabilityHandle::Audit(AuditCapability::new(descriptor))
    }

    /// Creates a metrics capability handle.
    ///
    /// The result takes ownership of `descriptor`.
    pub fn metrics(descriptor: CapabilityDescriptor) -> Self {
        CapabilityHandle::Metrics(MetricsCapability::new(descriptor))
    }

    /// Creates a plugin capability handle.
    ///
    /// The result takes ownership of `descriptor`.
    pub fn plugin(descriptor: CapabilityDescriptor) -> Self {
        CapabilityHandle::Plugin(PluginCapability::new(descriptor))
    }

    /// Creates a reference capability handle.
    ///
    /// The result takes ownership of `descriptor`.
    pub fn reference(descriptor: CapabilityDescriptor) -> Self {
        CapabilityHandle::Ref(RefCapability::new(descriptor))
    }

    /// Creates a security capability handle.
    ///
    /// The result takes ownership of `descriptor`.
    pub fn security(descriptor: CapabilityDescriptor) -> Self {
        CapabilityHandle::Security(SecurityCapability::new(descriptor))
    }

    /// Borrows the descriptor of the registered capability.
    pub fn descriptor(&self) -> &CapabilityDescriptor {
        match self {
            CapabilityHandle::Gc(cap) => cap.descriptor(),
            CapabilityHandle::Io(cap) => cap.descriptor(),
            CapabilityHandle::Async(cap) => cap.descriptor(),
            CapabilityHandle::Audit(cap) => cap.descriptor(),
            CapabilityHandle::Metrics(cap) => cap.descriptor(),
            CapabilityHandle::Plugin(cap) => cap.descriptor(),
            CapabilityHandle::Security(cap) => cap.descriptor(),
            CapabilityHandle::Ref(cap) => cap.descriptor(),
        }
    }

    /// Mutably borrows the descriptor.
    pub fn descriptor_mut(&mut self) -> &mut CapabilityDescriptor {
        match self {
            CapabilityHandle::Gc(cap) => cap.descriptor_mut(),
            CapabilityHandle::Io(cap) => cap.descriptor_mut(),
            CapabilityHandle::Async(cap) => cap.descriptor_mut(),
            CapabilityHandle::Audit(cap) => cap.descriptor_mut(),
            CapabilityHandle::Metrics(cap) => cap.descriptor_mut(),
            CapabilityHandle::Plugin(cap) => cap.descriptor_mut(),
            CapabilityHandle::Security(cap) => cap.descriptor_mut(),
            CapabilityHandle::Ref(cap) => cap.descriptor_mut(),
        }
    }

    /// Returns the `GcCapability` if this handle contains one.
    pub fn as_gc(&self) -> Option<&GcCapability> {
        match self {
            CapabilityHandle::Gc(cap) => Some(cap),
            _ => None,
        }
    }

    /// Returns the `SecurityCapability` if this handle contains one.
    pub fn as_security(&self) -> Option<&SecurityCapability> {
        match self {
            CapabilityHandle::Security(cap) => Some(cap),
            _ => None,
        }
    }

    /// Returns the `IoCapability` if this handle contains one.
    pub fn as_io(&self) -> Option<&IoCapability> {
        match self {
            CapabilityHandle::Io(cap) => Some(cap),
            _ => None,
        }
    }

    /// Returns the `AsyncRuntimeCapability` if this handle contains one.
    pub fn as_async(&self) -> Option<&AsyncRuntimeCapability> {
        match self {
            CapabilityHandle::Async(cap) => Some(cap),
            _ => None,
        }
    }

    /// Returns the `RefCapability` if this handle contains one.
    pub fn as_reference(&self) -> Option<&RefCapability> {
        match self {
            CapabilityHandle::Ref(cap) => Some(cap),
            _ => None,
        }
    }
}

impl From<IoCapability> for CapabilityHandle {
    fn from(value: IoCapability) -> Self {
        Self::Io(value)
    }
}
