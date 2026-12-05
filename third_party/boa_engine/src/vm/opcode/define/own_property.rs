use crate::{
    Context, JsNativeError, JsResult,
    object::{
        internal_methods::{
            InternalMethodPropertyContext, define_new_ordinary_data_property,
            has_ordinary_property_methods,
        },
        shape::slot::Slot,
    },
    property::{PropertyDescriptor, PropertyKey},
    vm::opcode::{IndexOperand, Operation, RegisterOperand},
};

/// `DefineOwnPropertyByName` implements the Opcode Operation for `Opcode::DefineOwnPropertyByName`
///
/// Operation:
///  - Defines a own property of an object by name.
#[derive(Debug, Clone, Copy)]
pub(crate) struct DefineOwnPropertyByName;

impl DefineOwnPropertyByName {
    #[inline(always)]
    pub(crate) fn operation(
        (object, value, index): (RegisterOperand, RegisterOperand, IndexOperand),
        context: &mut Context,
    ) -> JsResult<()> {
        let object = context.vm.get_register(object.into()).clone();
        let value = context.vm.get_register(value.into()).clone();
        let name = context
            .vm
            .frame()
            .code_block()
            .constant_string(index.into());
        let object = object.to_object(context)?;
        let name: PropertyKey = name.into();
        if define_new_ordinary_data_property(&object, &name, &value, &mut Slot::new()) {
            return Ok(());
        }
        object.__define_own_property__(
            &name,
            PropertyDescriptor::builder()
                .value(value.clone())
                .writable(true)
                .enumerable(true)
                .configurable(true)
                .build(),
            &mut InternalMethodPropertyContext::new(context),
        )?;
        Ok(())
    }
}

impl Operation for DefineOwnPropertyByName {
    const NAME: &'static str = "DefineOwnPropertyByName";
    const INSTRUCTION: &'static str = "INST - DefineOwnPropertyByName";
    const COST: u8 = 4;
}

/// `DefineOwnPropertyByValue` implements the Opcode Operation for `Opcode::DefineOwnPropertyByValue`
///
/// Operation:
///  - Defines a own property of an object by value.
/// `DefineOwnPropertyByNameCached` implements the Opcode Operation for
/// `Opcode::DefineOwnPropertyByNameCached`
///
/// Operation:
///  - Defines a own property of an object by name, through an inline cache.
#[derive(Debug, Clone, Copy)]
pub(crate) struct DefineOwnPropertyByNameCached;

impl DefineOwnPropertyByNameCached {
    #[inline(always)]
    pub(crate) fn operation(
        (object, value, index): (RegisterOperand, RegisterOperand, IndexOperand),
        context: &mut Context,
    ) -> JsResult<()> {
        let object = context.vm.get_register(object.into()).clone();
        let value = context.vm.get_register(value.into()).clone();
        let object = object.to_object(context)?;
        let ic = &context.vm.frame().code_block().ic[usize::from(index)];

        let object_borrowed = object.borrow();
        if object_borrowed.extensible
            && has_ordinary_property_methods(&object)
            && let Some((shape, _)) = ic.addition(object_borrowed.shape())
        {
            drop(object_borrowed);
            object
                .borrow_mut()
                .properties_mut()
                .append_with_shape(shape, value);
            return Ok(());
        }
        let shape = object_borrowed.shape().clone();
        drop(object_borrowed);

        let name: PropertyKey = ic.name.clone().into();
        let mut slot = Slot::new();
        if define_new_ordinary_data_property(&object, &name, &value, &mut slot) {
            let ic = &context.vm.frame().code_block().ic[usize::from(index)];
            ic.set_addition(&shape, object.borrow().shape(), slot, None);
            return Ok(());
        }
        object.__define_own_property__(
            &name,
            PropertyDescriptor::builder()
                .value(value.clone())
                .writable(true)
                .enumerable(true)
                .configurable(true)
                .build(),
            &mut InternalMethodPropertyContext::new(context),
        )?;
        Ok(())
    }
}

impl Operation for DefineOwnPropertyByNameCached {
    const NAME: &'static str = "DefineOwnPropertyByNameCached";
    const INSTRUCTION: &'static str = "INST - DefineOwnPropertyByNameCached";
    const COST: u8 = 4;
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct DefineOwnPropertyByValue;

impl DefineOwnPropertyByValue {
    #[inline(always)]
    pub(crate) fn operation(
        (value, key, object): (RegisterOperand, RegisterOperand, RegisterOperand),
        context: &mut Context,
    ) -> JsResult<()> {
        let value = context.vm.get_register(value.into()).clone();
        let key = context.vm.get_register(key.into()).clone();
        let object = context.vm.get_register(object.into()).clone();
        let object = object.to_object(context)?;
        let key = key.to_property_key(context)?;
        let success = object.__define_own_property__(
            &key,
            PropertyDescriptor::builder()
                .value(value.clone())
                .writable(true)
                .enumerable(true)
                .configurable(true)
                .build(),
            &mut InternalMethodPropertyContext::new(context),
        )?;
        if !success {
            return Err(JsNativeError::typ()
                .with_message("failed to defined own property")
                .into());
        }
        Ok(())
    }
}

impl Operation for DefineOwnPropertyByValue {
    const NAME: &'static str = "DefineOwnPropertyByValue";
    const INSTRUCTION: &'static str = "INST - DefineOwnPropertyByValue";
    const COST: u8 = 4;
}
