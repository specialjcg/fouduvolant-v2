module View.ScoreForm exposing (ScoreForm, scoreForm)

import Html exposing (..)
import Html.Attributes exposing (attribute, class, placeholder, type_, value)
import Html.Events exposing (onClick, onInput, onSubmit)
import Types exposing (..)


{-| Two score fields and their buttons: a live score (empty fields, no
cancel) or a correction (pre-filled fields, cancel button).
-}
type alias ScoreForm =
    { matchId : String
    , scores : ( String, String )
    , submit : Msg
    , cancel : Maybe Msg
    , layout : String
    }


scoreForm : ScoreForm -> Html Msg
scoreForm form =
    let
        ( a, b ) =
            form.scores
    in
    Html.form [ class form.layout, onSubmit form.submit ]
        ([ scoreInput form.matchId 0 a
         , text "-"
         , scoreInput form.matchId 1 b
         , button [] [ text "OK" ]
         ]
            ++ cancelButton form.cancel
        )


scoreInput : String -> Int -> String -> Html Msg
scoreInput matchId side current =
    input
        [ class "score"
        , type_ "text"
        , attribute "inputmode" "numeric"
        , attribute "pattern" "[0-9]*"
        , attribute "autocomplete" "off"
        , placeholder "0"
        , value current
        , onInput (SetScore matchId side)
        ]
        []


cancelButton : Maybe Msg -> List (Html Msg)
cancelButton maybeCancel =
    case maybeCancel of
        Just cancel ->
            [ button [ type_ "button", class "secondary", onClick cancel ] [ text "✕" ] ]

        Nothing ->
            []
