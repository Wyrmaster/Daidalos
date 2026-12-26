#include "daidalos-kernel/src/internal.h"

#include <Standard_DomainError.hxx>

extern "C" const char *daidalos_test_hook(int kind) {
  thread_local std::string message;
  try {
    daidalos::guarded([kind] {
      if (kind == 0) {
        throw Standard_DomainError("deliberate OCCT failure");
      }
      if (kind == 1) {
        throw std::logic_error("deliberate std failure");
      }
      throw 42;
    });
  } catch (const std::exception &error) {
    message = error.what();
  }
  return message.c_str();
}
