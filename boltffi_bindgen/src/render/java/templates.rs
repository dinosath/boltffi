use askama::Template;

use super::plan::*;
use super::JavaBackend;

#[derive(Template)]
#[template(path = "java/module.txt", escape = "none")]
pub struct JavaModuleTemplate<'a> {
    module: &'a JavaModule,
}

impl<'a> JavaModuleTemplate<'a> {
    pub fn new(module: &'a JavaModule) -> Self {
        Self { module }
    }
}

#[derive(Template)]
#[template(path = "java/module_ffm.txt", escape = "none")]
pub struct JavaModuleFFMTemplate<'a> {
    module: &'a JavaModule,
}

impl<'a> JavaModuleFFMTemplate<'a> {
    pub fn new(module: &'a JavaModule) -> Self {
        Self { module }
    }
}

pub struct JavaEmitter;

impl JavaEmitter {
    pub fn emit(module: &JavaModule) -> String {
        match module.backend {
            JavaBackend::JNI => JavaModuleTemplate::new(module).render().unwrap(),
            JavaBackend::FFM => JavaModuleFFMTemplate::new(module).render().unwrap(),
        }
    }
}
