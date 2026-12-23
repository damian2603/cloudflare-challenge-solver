use crate::bindings::{v8_str, Res, Throw};
use crate::dom::NodeId;
use crate::host;

#[macro_export]
macro_rules! h {
  ($name:ident($scope:ident, $args:ident, $rv:ident) $body:block) => {
    #[allow(unused_variables, unused_mut)]
    pub fn $name<'s, 'i>($scope: &mut v8::PinScope<'s, 'i>, $args: &v8::FunctionCallbackArguments<'s>, $rv: &mut v8::ReturnValue<'s, v8::Value>) -> $crate::bindings::Res $body
  };
}

pub fn set_str<'s>(scope: &mut v8::PinScope<'s, '_>, rv: &mut v8::ReturnValue<'s, v8::Value>, text: &str) -> Res {
  rv.set(v8_str(scope, text).into());
  Ok(())
}

pub fn set_opt_str<'s>(scope: &mut v8::PinScope<'s, '_>, rv: &mut v8::ReturnValue<'s, v8::Value>, text: Option<&str>) -> Res {
  match text {
    Some(text) => rv.set(v8_str(scope, text).into()),
    None => rv.set_null(),
  }
  Ok(())
}

pub fn set_node<'s>(scope: &mut v8::PinScope<'s, '_>, rv: &mut v8::ReturnValue<'s, v8::Value>, node: Option<NodeId>) -> Res {
  let value = host::node_value(scope, node);
  rv.set(value);
  Ok(())
}

pub fn arg_string<'s>(scope: &mut v8::PinScope<'s, '_>, args: &v8::FunctionCallbackArguments<'s>, index: i32) -> Result<String, Throw> {
  host::to_string(scope, args.get(index))
}

pub fn arg_opt_string<'s>(scope: &mut v8::PinScope<'s, '_>, args: &v8::FunctionCallbackArguments<'s>, index: i32) -> Result<Option<String>, Throw> {
  let value = args.get(index);
  if value.is_null_or_undefined() {
    return Ok(None);
  }
  host::to_string(scope, value).map(Some)
}

pub fn arg_f64<'s>(scope: &mut v8::PinScope<'s, '_>, args: &v8::FunctionCallbackArguments<'s>, index: i32) -> Result<f64, Throw> {
  args.get(index).number_value(scope).ok_or(Throw::Pending)
}

pub fn arg_i32<'s>(scope: &mut v8::PinScope<'s, '_>, args: &v8::FunctionCallbackArguments<'s>, index: i32) -> Result<i32, Throw> {
  args.get(index).int32_value(scope).ok_or(Throw::Pending)
}

pub fn arg_u32<'s>(scope: &mut v8::PinScope<'s, '_>, args: &v8::FunctionCallbackArguments<'s>, index: i32) -> Result<u32, Throw> {
  args.get(index).uint32_value(scope).ok_or(Throw::Pending)
}

pub fn arg_bool<'s>(scope: &mut v8::PinScope<'s, '_>, args: &v8::FunctionCallbackArguments<'s>, index: i32) -> bool {
  args.get(index).boolean_value(scope)
}

pub fn need(args: &v8::FunctionCallbackArguments, required: i32, method: &str, iface: &str) -> Res {
  let count = args.length();
  if count < required {
    return Err(Throw::Type(format!("Failed to execute '{method}' on '{iface}': {required} argument{} required, but only {count} present.", if required == 1 { "" } else { "s" })));
  }
  Ok(())
}

pub fn arg_node<'s>(scope: &mut v8::PinScope<'s, '_>, args: &v8::FunctionCallbackArguments<'s>, index: i32, method: &str, iface: &str) -> Result<NodeId, Throw> {
  host::value_node(scope, args.get(index)).ok_or_else(|| Throw::Type(format!("Failed to execute '{method}' on '{iface}': parameter {} is not of type 'Node'.", index + 1)))
}

pub fn arg_opt_node<'s>(scope: &mut v8::PinScope<'s, '_>, args: &v8::FunctionCallbackArguments<'s>, index: i32, method: &str, iface: &str) -> Result<Option<NodeId>, Throw> {
  let value = args.get(index);
  if value.is_null_or_undefined() {
    return Ok(None);
  }
  arg_node(scope, args, index, method, iface).map(Some)
}

pub fn get_prop<'s>(scope: &mut v8::PinScope<'s, '_>, object: v8::Local<'s, v8::Object>, name: &str) -> Option<v8::Local<'s, v8::Value>> {
  let key = v8_str(scope, name);
  object.get(scope, key.into())
}

pub fn set_prop<'s>(scope: &mut v8::PinScope<'s, '_>, object: v8::Local<'s, v8::Object>, name: &str, value: v8::Local<'s, v8::Value>) {
  let key = v8_str(scope, name);
  object.set(scope, key.into(), value);
}

pub fn dict_string<'s>(scope: &mut v8::PinScope<'s, '_>, dict: v8::Local<'s, v8::Value>, name: &str) -> Option<String> {
  if !dict.is_object() {
    return None;
  }
  let object = dict.to_object(scope)?;
  let value = get_prop(scope, object, name)?;
  if value.is_undefined() {
    return None;
  }
  Some(value.to_rust_string_lossy(scope))
}

pub fn dict_bool<'s>(scope: &mut v8::PinScope<'s, '_>, dict: v8::Local<'s, v8::Value>, name: &str) -> Option<bool> {
  if !dict.is_object() {
    return None;
  }
  let object = dict.to_object(scope)?;
  let value = get_prop(scope, object, name)?;
  if value.is_undefined() {
    return None;
  }
  Some(value.boolean_value(scope))
}

pub fn dict_f64<'s>(scope: &mut v8::PinScope<'s, '_>, dict: v8::Local<'s, v8::Value>, name: &str) -> Option<f64> {
  if !dict.is_object() {
    return None;
  }
  let object = dict.to_object(scope)?;
  let value = get_prop(scope, object, name)?;
  if value.is_undefined() {
    return None;
  }
  value.number_value(scope)
}

pub fn dict_value<'s>(scope: &mut v8::PinScope<'s, '_>, dict: v8::Local<'s, v8::Value>, name: &str) -> Option<v8::Local<'s, v8::Value>> {
  if !dict.is_object() {
    return None;
  }
  let object = dict.to_object(scope)?;
  let value = get_prop(scope, object, name)?;
  if value.is_undefined() {
    return None;
  }
  Some(value)
}

pub fn string_array<'s>(scope: &mut v8::PinScope<'s, '_>, values: &[String]) -> v8::Local<'s, v8::Array> {
  let items: Vec<v8::Local<v8::Value>> = values.iter().map(|value| v8_str(scope, value).into()).collect();
  v8::Array::new_with_elements(scope, &items)
}

pub fn json_to_v8<'s>(scope: &mut v8::PinScope<'s, '_>, value: &serde_json::Value) -> v8::Local<'s, v8::Value> {
  match value {
    serde_json::Value::Null => v8::null(scope).into(),
    serde_json::Value::Bool(flag) => v8::Boolean::new(scope, *flag).into(),
    serde_json::Value::Number(number) => v8::Number::new(scope, number.as_f64().unwrap_or(0.0)).into(),
    serde_json::Value::String(text) => v8_str(scope, text).into(),
    serde_json::Value::Array(items) => {
      let values: Vec<v8::Local<v8::Value>> = items.iter().map(|item| json_to_v8(scope, item)).collect();
      v8::Array::new_with_elements(scope, &values).into()
    }
    serde_json::Value::Object(map) => {
      let object = v8::Object::new(scope);
      for (key, item) in map {
        let value = json_to_v8(scope, item);
        set_prop(scope, object, key, value);
      }
      object.into()
    }
  }
}

pub fn member_name(args: &v8::FunctionCallbackArguments) -> String {
  let id = v8::Local::<v8::Integer>::try_from(args.data()).map(|data| data.value() as usize).unwrap_or(0);
  crate::bindings::REGISTRY.with(|registry| registry.borrow().members[id].name.clone())
}

pub fn call_function<'s>(scope: &mut v8::PinScope<'s, '_>, function: v8::Local<'s, v8::Value>, this: v8::Local<'s, v8::Value>, args: &[v8::Local<'s, v8::Value>], label: &str) -> Option<v8::Local<'s, v8::Value>> {
  let function = v8::Local::<v8::Function>::try_from(function).ok()?;
  let realm = function.get_creation_context(scope).map(|context| host::realm_id_of(scope, context));
  let entry = host::js_enter();
  v8::tc_scope!(let tc, scope);
  let result = function.call(tc, this, args);
  host::js_exit(entry, realm, label);
  if result.is_none() {
    if let Some(exception) = tc.exception() {
      host::report_exception(tc, exception, label);
      let realm = host::realm_of_context(tc);
      crate::impls::window::fire_error_event(tc, realm, exception);
    }
    return None;
  }
  result.map(|value| v8::Local::new(tc, value))
}

pub fn sequence_values<'s>(scope: &mut v8::PinScope<'s, '_>, value: v8::Local<'s, v8::Value>, context: &str) -> Result<Vec<v8::Local<'s, v8::Value>>, Throw> {
  let not_sequence = || Throw::Type(format!("{context}: The provided value cannot be converted to a sequence."));
  let object = value.to_object(scope).filter(|_| value.is_object()).ok_or_else(not_sequence)?;
  let iterator_key = v8::Symbol::get_iterator(scope);
  let method = object.get(scope, iterator_key.into()).ok_or(Throw::Pending)?;
  let method = v8::Local::<v8::Function>::try_from(method).map_err(|_| not_sequence())?;
  let iterator = method.call(scope, object.into(), &[]).ok_or(Throw::Pending)?;
  let iterator = iterator.to_object(scope).filter(|_| iterator.is_object()).ok_or_else(|| Throw::Type("Result of the Symbol.iterator method is not an object".into()))?;
  let next = get_prop(scope, iterator, "next").ok_or(Throw::Pending)?;
  let next = v8::Local::<v8::Function>::try_from(next).map_err(|_| Throw::Type("next is not a function".into()))?;
  let mut values = Vec::new();
  loop {
    let step = next.call(scope, iterator.into(), &[]).ok_or(Throw::Pending)?;
    let step = step.to_object(scope).filter(|_| step.is_object()).ok_or_else(|| Throw::Type(format!("Iterator result {} is not an object", step.to_rust_string_lossy(scope))))?;
    let done = get_prop(scope, step, "done").ok_or(Throw::Pending)?;
    if done.boolean_value(scope) {
      return Ok(values);
    }
    values.push(get_prop(scope, step, "value").ok_or(Throw::Pending)?);
  }
}

