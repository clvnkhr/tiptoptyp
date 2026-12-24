"""macOS virtual key codes from HIToolbox/Events.h."""
from enum import IntEnum, unique


@unique
class Key(IntEnum):
    A = 0
    S = 1
    D = 2
    F = 3
    H = 4
    G = 5
    Z = 6
    X = 7
    C = 8
    V = 9
    Q = 12
    W = 13
    R = 15
    Y = 16
    T = 17
    DIGIT_1 = 18
    DIGIT_2 = 19
    DIGIT_3 = 20
    DIGIT_5 = 23
    EQUAL = 24
    DIGIT_0 = 29
    O = 31
    U = 32
    I = 34
    P = 35
    RETURN = 36
    L = 37
    J = 38
    K = 40
    SEMICOLON = 41
    COMMA = 43
    SLASH = 44
    N = 45
    M = 46
    PERIOD = 47
    TAB = 48
    SPACE = 49
    GRAVE = 50
    DELETE = 51
    ESCAPE = 53
    F12 = 111
    HOME = 115
    END = 119
    F1 = 122
    LEFT = 123
    RIGHT = 124
    DOWN = 125
    UP = 126
